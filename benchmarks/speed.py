"""Time stock, current executable, persistent builtin and optionally a prior build."""
import argparse
from functools import partial
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from project import run_project
from run import BIN, env, measure, metadata, run

parser = argparse.ArgumentParser()
parser.add_argument("--rounds", type=int, default=24)
parser.add_argument("--project", type=Path)
parser.add_argument("--baseline", type=Path, help="directory with the previous executables")
parser.add_argument("--out", type=Path, default=BIN / "speed.json")
args = parser.parse_args()
if args.rounds < 2:
    parser.error("--rounds must be at least 2")
meta = metadata(args.rounds)
meta["columns"] = ["stock", "executable", "builtin"]
meta["uncached_columns"] = ["stock", "builtin"]
files = {name: BIN / "modules" / name for name in ("sqcore.so", "sqsearch.so")}
if args.baseline:
    meta["columns"].append("previous")
    files.update({"previous/" + name: args.baseline / name for name in ("rg", "squid-tools")})
for name, path in files.items():
    meta["sha256"][name] = hashlib.sha256(path.read_bytes()).hexdigest()

# Separate the one-time load from the steady-state command timings.
load = """set -eu
zmodload zsh/datetime
typeset -F 9 start=$EPOCHREALTIME
source ./aliases.zsh
print $(( (EPOCHREALTIME - start) * 1000000 ))
"""
meta["load_us"] = [float(subprocess.check_output(["zsh", "-f", "-c", load], env=env))
                   for _ in range(args.rounds)]
bench = partial(measure, modules=True, baseline=args.baseline)
print("Case (µs)                       ", *meta["columns"], "stock/builtin", flush=True)
with tempfile.TemporaryDirectory(dir=BIN) as folder:
    work = Path(folder)
    rows = run(args.rounds, work, bench)
    for group, a, b in [("literal", "open_line", "header"), ("regex", "^io .*input", "^func .*header")]:
        key = "rg.changing." + group
        rows[key] = bench(key, "rg", ["-n", a, work / "medium.sq"], args.rounds, "guard", alternate=b)
if args.project:
    rev, cases = run_project(args.project.resolve(), bench, args.rounds, args.rounds)
    meta["project"] = rev
    rows.update(cases)
meta["load_end"] = os.getloadavg()
args.out.write_text(json.dumps({"meta": meta, "cases": rows}) + "\n")
