"""Summarize the in-process benchmark without discarding slow cases."""
import json
from pathlib import Path
from statistics import median
import sys

from workload import model, usage

run = json.loads(Path(sys.argv[1]).read_text())
meta = run["meta"]
samples = {key: v["samples_us"] for key, v in run["cases"].items()}
times = {key: [median(col) for col in zip(*values)] for key, values in samples.items()}
gains = {key: median(r[0] - r[2] for r in values) for key, values in samples.items()}
gains["rg.fallback"] = min(0, gains["rg.fallback"])
sizes = ["small", "medium", "large"]
tools = ["rg", "head", "tail", "cat", "wc", "nl", "cut"]


def row(*items):
    print("| " + " | ".join(map(str, items)) + " |")


def table(*items):
    row(*items)
    row("---", *["---:"] * (len(items) - 1))


def score(keys, arm=2):
    ratios = [times[k][0] / times[k][arm] for k in keys]
    return f"{sum(x >= 10 for x in ratios)}/{len(ratios)}"


print("# Squid Tools in a persistent zsh\n")
print("Each speedup divides the stock median by the candidate median. "
      "A value below 1× means the candidate was slower. "
      "The 10× counts use unrounded times. [Method](README.md) · [Raw samples](speed.json)\n")
table("Workload", "Executable ≥10×", "Builtin ≥10×")
groups = {}
for size in sizes:
    groups[size + " file"] = [k for k in times if f".{size}." in k and not k.endswith(".pipe")]
groups["Pipelines"] = [k for k in times if k.endswith(".pipe")]
groups["Synthetic tree"] = ["rg.tree", "rg.files", "rg.count", "rg.list"]
groups["Changing queries"] = [k for k in times if ".changing." in k]
if "project" in meta:
    groups["Standard library"] = [k for k in times if ".project." in k]
    groups["Compiler tree"] = [k for k in times if k.startswith("compiler.")]
all_keys = [key for keys in groups.values() for key in keys]
assert sorted(all_keys + ["rg.fallback"]) == sorted(times)
for label, keys in [*groups.items(), ("Total excluding delegation", all_keys)]:
    row(label, score(keys, 1), score(keys))

print("\n## Estimated seconds saved with builtins\n")
print("The [usage model](README.md#alias-model) assumes 4,478 sessions. "
      "It substitutes prefixed commands for compatible coreutils calls and the guarded function for search. "
      "It uses median paired differences, caps delegation savings at zero and holds pipe size fixed. "
      "Positive numbers mean savings. Results exclude shell setup and assume serial commands. "
      "Repeated search patterns and the load on this machine can inflate the estimate.\n")
table("Tool", *sizes)
totals = [0.0] * 3
for tool in tools:
    values = [sum(n * gains[key] for key, n in model(tool, size, usage).items()) / 1e6 for size in sizes]
    totals = [x + y for x, y in zip(totals, values)]
    row(tool, *(f"{v:+,.1f}" for v in values))
row("All seven", *(f"{v:+,.1f}" for v in totals))
load = median(meta["load_us"])
print(f"\nLoading the modules and search function took a median {load:,.0f} µs per shell "
      f"({load * 4478 / 1e6:.1f} seconds if loaded once per session). "
      "Shell startup itself is excluded.\n")
print("## Median wall times in microseconds\n")
print("Search includes the zsh function for single files and changing queries in the builtin column. "
      "The executable columns call binaries directly. In the delegation row the function calls stock ripgrep. "
      "Tree rows use the search implementation directly in all columns.\n")
table("Case", "Rounds", *meta["columns"], "Stock / executable", "Stock / builtin")
for key, t in times.items():
    row(key, len(samples[key]), *(f"{v:,.1f}" for v in t), f"{t[0]/t[1]:.2f}×", f"{t[0]/t[2]:.2f}×")
print(f"\n{meta['cpu']} · {meta['platform']}\n")
print(" · ".join(meta["versions"].values()) + "\n")
print(f"One-minute system load went from {meta['load_start'][0]:.1f} to {meta['load_end'][0]:.1f}. "
      "Scheduling delays affect fresh processes especially strongly. Rerun on the target machine.")
if "project" in meta:
    print(f"\nSquid project revision `{meta['project']}`.")
