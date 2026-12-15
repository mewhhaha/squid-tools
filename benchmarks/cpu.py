"""Cross-check scheduling effects using user + system CPU for entire batches."""
import json
from pathlib import Path
import resource
import shutil
import statistics
import subprocess
import tempfile

from run import BIN, HERE, TOOLS, env

BATCH = 64
script = """
set -eu
source ./aliases.zsh
n=$1
mode=$2
shift 2
if [[ $mode == pipe ]]; then
    payload="$(< benchmarks/fixtures/source.sq)"
    repeat $n; do print -r -- "$payload" | "$@" >/dev/null; done
else
    repeat $n; do "$@" >/dev/null; done
fi
"""


def cpu():
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    return usage.ru_utime + usage.ru_stime


def compare(tool, args, mode="file"):
    stock = shutil.which(tool)
    builtin = tool
    samples = [[], []]
    for i in range(4):
        for j in (i % 2, 1 - i % 2):
            cmd = (stock, builtin)[j]
            start = cpu()
            subprocess.run(["zsh", "-f", "-c", script, "bench", str(BATCH), mode, cmd, *args],
                           env=env, check=True, timeout=60)
            samples[j].append(round((cpu() - start) * 1e6 / BATCH, 2))
    a, b = map(statistics.median, samples)
    print(f"{tool} {mode}: {a:.1f} {b:.1f} µs CPU {a/b:.1f}×", flush=True)
    return samples


with tempfile.TemporaryDirectory(dir=BIN) as folder:
    file = Path(folder) / "medium.sq"
    file.write_bytes((HERE / "fixtures/source.sq").read_bytes() * 16)
    cases = {"true": compare("true", [])}
    for tool, args in TOOLS.items():
        cases[tool] = compare(tool, [*args, file])
    for pattern in ("open_line", "left|open_line|lines", r"\b(left|open_line)\b"):
        cases["rg " + pattern] = compare("rg", ["-n", pattern, file])
    for flag, pattern in (("-n", "open_line"), ("-En", "left|open_line|lines"), ("-En", r"\b(left|open_line)\b")):
        cases["grep " + pattern] = compare("grep", [flag, pattern, file])
    cases["head.pipe"] = compare("head", TOOLS["head"], "pipe")
(BIN / "cpu.json").write_text(json.dumps({"batch": BATCH, "cpu_us": cases}, indent=2) + "\n")
