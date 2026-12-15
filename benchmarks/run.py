"""Measure external commands and optional builtins in a warm zsh. No historical commands run."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
HERE = ROOT / "benchmarks"
BIN = ROOT / "build"
os.chdir(ROOT)
env = dict(os.environ, LC_ALL="C")
for var in ("RIPGREP_CONFIG_PATH", "POSIXLY_CORRECT", "SQ_BENCH_MODULE", "SQ_BENCH_BASE", "SQ_BENCH_ALTERNATE"):
    env.pop(var, None)

TOOLS = {"head": ["-n", "40"], "tail": ["-n", "40"], "wc": ["-l"],
         "cat": [], "cut": ["-c", "1-80"], "nl": ["-ba"], "sed": ["-n", "1,40p"]}
PATTERNS = {
    "literal": ["open_line", "return", "unknown_identifier"],
    "alternation": ["left|open_line|lines", "word_count|fn_name", "start|header"],
    "regex": [r"^func .*U64", r"\b(left|open_line)\b", r"input\[i\]"],
}
GREP_FLAGS = {"literal": ["-n"], "alternation": ["-En"], "regex": ["-En"]}


def measure(key, tool, args, rounds, mode="direct", unordered=False, *,
            modules=False, baseline=None, alternate=None):
    ref = shutil.which(tool)
    binary = BIN / tool
    if not ref or binary.samefile(ref):
        raise SystemExit(f"Put the original {tool} on PATH")
    payload = (HERE / "fixtures/source.sq").read_bytes() if mode == "pipe" else None

    def check(cmd, args):
        p = subprocess.run([*cmd, *args], input=payload, env=env, capture_output=True, timeout=15)
        assert p.returncode in (0, 1) and not p.stderr, (key, p.stderr[:200])
        result = sorted(p.stdout.splitlines()) if unordered else p.stdout
        return p.returncode, result

    shell = ["zsh", "-f", "-c"]
    commands = [[binary]]
    timing_env = env.copy()
    if modules:
        name = tool
        timing_env["SQ_BENCH_MODULE"] = name
        timing_env["SQUID_TOOLS_CACHE"] = "1"
        commands.append([*shell, 'source ./aliases.zsh && "$@"', "bench", name])
        if baseline:
            commands.append([baseline / tool])
            timing_env["SQ_BENCH_BASE"] = str(baseline / tool)
    stock = check([ref], args)
    for cmd in commands:
        assert stock == check(cmd, args), f"output mismatch in {key}, {cmd}"
    if alternate:
        timing_env["SQ_BENCH_ALTERNATE"] = alternate
        alt_args = [args[0], alternate, *args[2:]]
        other = check([ref], alt_args)
        assert other[0] == stock[0]
        for cmd in commands:
            assert other == check(cmd, alt_args), f"alternate mismatch in {key}, {cmd}"
    def time_case(environment):
        output = subprocess.check_output(
            ["zsh", "-f", HERE / "time.zsh", mode, str(rounds), ref, binary, str(stock[0]), *args],
            env=environment, text=True, timeout=180)
        rows = [list(map(float, s.split())) for s in output.splitlines()]
        assert len(rows) == rounds
        return rows

    pairs = time_case(timing_env)
    if modules:
        med = [statistics.median(c) for c in zip(*pairs)]
        assert len(med) == (4 if baseline else 3)
        print(f"{key:32} " + " ".join(f"{m:8.1f}" for m in med) + f" {med[0]/med[2]:6.1f}×", flush=True)
        uncached = time_case(dict(timing_env, SQUID_TOOLS_CACHE="0"))
        assert all(len(row) == 2 for row in uncached)
        return {"mode": mode, "samples_us": pairs, "uncached_us": uncached}
    left, right = (statistics.median(c) for c in zip(*pairs))
    delta = statistics.median(a - b for a, b in pairs)
    print(f"{key:32} {left:8.1f} {right:8.1f} {delta:+9.1f}", flush=True)
    return {"mode": mode, "pairs_us": pairs}


def run(rounds, work, measure=measure):
    rows = {}
    source = (HERE / "fixtures/source.sq").read_bytes()
    for size, copies in [("small", 1), ("medium", 16), ("large", 512)]:
        path = work / (size + ".sq")
        path.write_bytes(source * copies)
        reps = rounds if size != "large" else max(12, rounds // 4)
        for group, pats in PATTERNS.items():
            for i, pattern in enumerate(pats):
                key = f"rg.{size}.{group}.{i}"
                rows[key] = measure(key, "rg", ["-n", pattern, path], reps, "guard")
                gkey = f"grep.{size}.{group}.{i}"
                rows[gkey] = measure(gkey, "grep", [*GREP_FLAGS[group], pattern, path], reps, "guard")
        for tool, args in TOOLS.items():
            key = f"{tool}.{size}.file"
            rows[key] = measure(key, tool, [*args, path], reps)
    for tool, args in TOOLS.items():
        rows[f"{tool}.small.pipe"] = measure(f"{tool}.small.pipe", tool, args, rounds, "pipe")
    rows["grep.small.pipe"] = measure("grep.small.pipe", "grep", ["-v", "open_line"], rounds, "pipe")
    # Include the real wrapper cost of delegating a non-selected option.
    rows["rg.fallback"] = measure("rg.fallback", "rg", ["-C1", "left", work / "small.sq"],
                                  rounds * 3, "fallback")
    rows["grep.fallback"] = measure("grep.fallback", "grep", ["-C1", "left", work / "small.sq"],
                                    rounds * 3, "fallback")
    tree = work / "tree"
    tree.mkdir()
    for i in range(256):
        (tree / f"{i}.sq").write_bytes(source + (b"needle\n" if i % 16 == 0 else b""))
    for label, args in [("tree", ["-n", "needle"]), ("files", ["--files", "-g", "*.sq"]),
                        ("count", ["-c", "header"]), ("list", ["-l", "open_line"])]:
        key = f"rg.{label}"
        rows[key] = measure(key, "rg", [*args, tree], rounds, unordered=True)
    rows["grep.tree"] = measure("grep.tree", "grep", ["-rn", "needle", tree], rounds, unordered=True)
    return rows


def metadata(rounds):
    return {"platform": platform.platform(), "load_start": os.getloadavg(), "rounds": rounds,
            "cpu": next(s.split(": ")[1] for s in Path("/proc/cpuinfo").read_text().splitlines()
                        if s.startswith("model name")),
            "source_bytes": (HERE / "fixtures/source.sq").stat().st_size,
            "versions": {tool: subprocess.check_output([tool, "--version"], text=True).splitlines()[0]
                         for tool in ("squid", "rg", "grep", "sed", "wc", "zsh", "rustc", "clang")},
            "sha256": {tool: hashlib.sha256(Path(path).read_bytes()).hexdigest() for tool, path in
                       [("rg", shutil.which("rg")), ("grep", shutil.which("grep")),
                        ("sed", shutil.which("sed")), ("build/rg", BIN / "rg"),
                        ("build/squid-tools", BIN / "squid-tools"), ("fixture", HERE / "fixtures/source.sq")]}}


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--rounds", type=int, default=80)
    parser.add_argument("--out", type=Path, default=ROOT / "build/results.json")
    args = parser.parse_args()
    if args.rounds < 2:
        parser.error("--rounds must be at least 2")
    meta = metadata(args.rounds)
    with tempfile.TemporaryDirectory(dir="build") as directory:
        rows = run(args.rounds, Path(directory))
    meta["load_end"] = os.getloadavg()
    args.out.write_text(json.dumps({"meta": meta, "cases": rows}) + "\n")
