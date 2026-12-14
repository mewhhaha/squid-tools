"""Cross-check the synthetic results on an existing Squid source tree."""
import json
from pathlib import Path
import subprocess
import sys
import os

from run import ROOT, measure

project = Path(sys.argv[1]).resolve()
rev = subprocess.check_output(["git", "-C", project, "rev-parse", "HEAD"], text=True).strip()
if subprocess.check_output(["git", "-C", project, "status", "--porcelain", "--", "std", "compiler-goose/src"]):
    raise SystemExit("Use a clean project source tree")
cases = {}
load = os.getloadavg()
for i, (file, patterns) in enumerate([
    ("std/io.sq", ["read_stdin", "stdout|stderr", r"^pub func .*write"]),
    ("std/regex.sq", ["is_match", "captures|compile_bytes|find_all", r"\bfind\b"]),
    ("std/bytes.sq", ["index_of_byte_view", "read_u32|write_u32", r"^pub func .*_view"]),
]):
    for group, pat in zip(("literal", "alternation", "regex"), patterns):
        key = f"rg.project.{group}.{i}"
        cases[key] = measure(key, "rg", ["-n", pat, project / file], 100, "guard")
for label, flags in [("tree", ["-n", "parse_module"]), ("glob", ["--files", "-g", "*.goose"]),
                     ("regex", ["-n", r"\b(check|parse)_module\b"])]:
    key = "compiler." + label
    cases[key] = measure(key, "rg", [*flags, project / "compiler-goose/src"], 40, unordered=True)
out = ROOT / "build/project.json"
out.write_text(json.dumps({"revision": rev, "load_start": load, "load_end": os.getloadavg(), "cases": cases}) + "\n")
