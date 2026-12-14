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
uncached = {key: v["uncached_us"] for key, v in run["cases"].items()}
no_reuse = {key: [median(col) for col in zip(*values)] for key, values in uncached.items()}
sizes = ["small", "medium", "large"]
tools = ["rg", "head", "tail", "cat", "wc", "nl", "cut"]


def row(*items):
    print("| " + " | ".join(map(str, items)) + " |")


def table(*items):
    row(*items)
    row("---", *["---:"] * (len(items) - 1))


def score(keys, series, arm):
    ratios = [series[k][0] / series[k][arm] for k in keys]
    return (f"{sum(x > 1 for x in ratios)}/{len(ratios)}",
            f"{sum(x >= 10 for x in ratios)}/{len(ratios)}",
            f"{median(ratios):.2f}×")


print("# Squid Tools under the original command names\n")
print("Each speedup divides the stock median by the candidate median. "
      "A value below 1× means the candidate was slower. "
      "Both runs check every command against the installed original. "
      "The no-reuse run disables the block cache and has its own stock reference. "
      "[Method](README.md) · [Raw samples](speed.json)\n")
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
table("Command", "Wins", "≥10×", "Median ratio", "Wins without reuse", "≥10× without reuse", "Median without reuse")
for tool in tools:
    keys = [k for k in all_keys if k.split(".")[0] == tool or (tool == "rg" and k.startswith("compiler."))]
    row(tool, *score(keys, times, 2), *score(keys, no_reuse, 1))
row("All", *score(all_keys, times, 2), *score(all_keys, no_reuse, 1))

print("\nThe median ratio gives each case for that tool equal weight. "
      "One control that delegates to stock ripgrep is shown separately. "
      "The timing harness rejects delegation in all other builtin cases.\n")
table("Workload", "Executable wins", "Executable ≥10×", "Builtin wins", "Builtin ≥10×")
for label, keys in [*groups.items(), ("Total excluding delegation", all_keys)]:
    row(label, *score(keys, times, 1)[:2], *score(keys, times, 2)[:2])

print("\n## Estimated seconds saved with builtins\n")
print("The [usage model](README.md#alias-model) assumes 4,478 sessions. "
      "It uses median paired differences, caps delegation savings at zero and holds pipe size fixed. "
      "Positive numbers mean savings. The estimate assumes serial commands. "
      "Repeated searches and machine load can inflate savings.\n")
table("Tool", *sizes, "Medium without reuse")
totals = [0.0] * 4
for tool in tools:
    values = []
    for size, data in [*((s, samples) for s in sizes), ("medium", uncached)]:
        def gain(key):
            diff = median(r[0] - r[-1 if data is uncached else 2] for r in data[key])
            return min(diff, 0) if key == "rg.fallback" else diff
        values.append(sum(n * gain(key) for key, n in model(tool, size, usage).items()) / 1e6)
    totals = [x + y for x, y in zip(totals, values)]
    row(tool, *(f"{v:+,.1f}" for v in values))
row("All seven", *(f"{v:+,.1f}" for v in totals))
load = median(meta["load_us"])
print(f"\nLoading the modules took a median {load:,.0f} µs per shell "
      f"({load * 4478 / 1e6:.1f} seconds if loaded once per session). "
      "Shell startup itself is excluded.\n")
print("## Median wall times in microseconds\n")
print("Stock and executable columns run fresh processes. The builtin uses the identical command name, "
      "arguments and redirections in a persistent zsh. The final column is the ratio of the two "
      "medians from a separate run with block reuse disabled.\n")
table("Case", "Rounds", *meta["columns"], "Stock / executable", "Stock / builtin", "Stock / builtin without reuse")
for key, t in times.items():
    a, b = no_reuse[key]
    row(key, len(samples[key]), *(f"{v:,.1f}" for v in t), f"{t[0]/t[1]:.2f}×", f"{t[0]/t[2]:.2f}×", f"{a/b:.2f}×")
print(f"\n{meta['cpu']} · {meta['platform']}\n")
print(" · ".join(meta["versions"].values()) + "\n")
print(f"One-minute system load went from {meta['load_start'][0]:.1f} to {meta['load_end'][0]:.1f}. "
      "Scheduling delays affect fresh processes especially strongly. Rerun on the target machine.")
if "project" in meta:
    print(f"\nSquid project revision `{meta['project']}`.")
