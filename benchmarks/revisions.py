"""Alternate two already-built revisions, each in a persistent zsh."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile

from project import run_project
from run import BIN, HERE, ROOT, env, run

# Time the user's command only. Let the controller alternate execution across
# two shells without ever timing a fork of the second shell.
WORKER = r"""
set -eu
source "$1/aliases.zsh"
zmodload zsh/datetime
function _squid_tools_original { return 99 }
mode=$2
expected=$3
cmd=$4
shift 4
[[ $(whence -w "$cmd") == "$cmd: builtin" ]]
if [[ $mode == pipe ]]; then
    payload="$(< benchmarks/fixtures/source.sq)"
fi
original=${2-}
idx=0
typeset -F 9 start
print ready
while read -r n; do
    repeat $n; do
        if [[ -n ${SQ_BENCH_ALTERNATE-} ]]; then
            if (( idx++ & 1 )); then
                argv[2]=$SQ_BENCH_ALTERNATE
            else
                argv[2]=$original
            fi
        fi
        rc=0
        start=$EPOCHREALTIME
        if [[ $mode == pipe ]]; then
            print -r -- "$payload" | "$cmd" "$@" >/dev/null || rc=$?
        else
            "$cmd" "$@" >/dev/null || rc=$?
        fi
        elapsed=$(( (EPOCHREALTIME - start) * 1000000 ))
        (( rc == expected )) || exit 1
        printf '%.1f\n' $elapsed
    done
done
"""


def measure(key, tool, args, rounds, mode="direct", unordered=False, alternate=None):
    if mode == "fallback" or tool not in baseline_tools:
        return None
    data = (HERE / "fixtures/source.sq").read_bytes() if mode == "pipe" else None

    def verify(cmd, environment=env, args=args):
        p = subprocess.run([*cmd, *args], input=data, capture_output=True, timeout=15, env=environment)
        assert not p.stderr and p.returncode in (0, 1), (key, p.stderr[:200], p.returncode)
        return p.returncode, sorted(p.stdout.splitlines()) if unordered else p.stdout

    stock = verify([shutil.which(tool)])
    if alternate:
        alt_args = [args[0], alternate, *args[2:]]
        alt_stock = verify([shutil.which(tool)], args=alt_args)
        assert alt_stock[0] == stock[0]
    rows = {}
    for cache in ("1", "0"):
        setting = dict(env, SQUID_TOOLS_CACHE=cache)
        if alternate:
            setting["SQ_BENCH_ALTERNATE"] = alternate
        workers = []
        try:
            for root in roots:
                command = ["zsh", "-f", "-c",
                    'source "$0/aliases.zsh" || exit 2; function _squid_tools_original { return 99 }; "$@"',
                    root, tool]
                expected = verify(command, setting)
                if alternate:
                    assert alt_stock == verify(command, setting, alt_args)
                assert stock == expected, (key, root)
                worker = subprocess.Popen(["zsh", "-f", "-c", WORKER, "measure", root, mode,
                                           str(stock[0]), tool, *args],
                                          stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                          text=True, env=setting)
                workers.append(worker)
                assert worker.stdout.readline().strip() == "ready", (key, root)
            values = [[], []]
            for i in range(-2, opts.batches):
                for j in (i % 2, 1 - i % 2):
                    worker = workers[j]
                    print(opts.batch, file=worker.stdin, flush=True)
                    batch = [float(worker.stdout.readline()) for _ in range(opts.batch)]
                    if i >= 0:
                        values[j] += batch
            rows[cache] = list(zip(*values))
        finally:
            for worker in workers:
                worker.stdin.close()
                worker.wait(timeout=10)
                worker.stdout.close()
        before, after = map(statistics.median, values)
        print(f"{key:31} cache={cache} {before:9.1f} {after:9.1f} {after/before-1:+7.1%}", flush=True)
    return rows


parser = argparse.ArgumentParser()
parser.add_argument("baseline", type=Path)
parser.add_argument("--project", type=Path)
parser.add_argument("--batches", type=int, default=12)
parser.add_argument("--batch", type=int, default=4)
parser.add_argument("--out", type=Path, default=BIN / "revisions.json")
opts = parser.parse_args()
if opts.batch < 1 or opts.batches < 2:
    parser.error("Use a positive batch size and at least two batches")
roots = [opts.baseline.resolve(), ROOT]
baseline_tools = set(subprocess.check_output(
    ["zsh", "-f", "-c", 'source "$0/aliases.zsh"; for t in cat head tail cut nl wc sed rg grep; do '
     '[[ $(whence -w "$t") == "$t: builtin" ]] && print $t; done; true', roots[0]],
    text=True, env=env
).split())
meta = {"loads": [os.getloadavg()], "batches": opts.batches, "batch": opts.batch,
        "modules": [{name: hashlib.sha256((root / "build/modules" / name).read_bytes()).hexdigest()
                     for name in ("sqcore.so", "sqsearch.so")} for root in roots]}
with tempfile.TemporaryDirectory(dir=BIN) as folder:
    rows = {k: v for k, v in run(opts.batches, Path(folder), measure).items() if v is not None}
    for group, a, b in [("literal", "open_line", "header"), ("regex", "^io .*input", "^func .*header")]:
        key = "rg.changing." + group
        rows[key] = measure(key, "rg", ["-n", a, Path(folder) / "medium.sq"], opts.batches, "guard", alternate=b)
if opts.project:
    rev, cases = run_project(opts.project.resolve(), measure)
    meta["project"] = rev
    rows.update({k: v for k, v in cases.items() if v is not None})
meta["loads"].append(os.getloadavg())
opts.out.write_text(json.dumps({"meta": meta, "cases": rows})+"\n")
