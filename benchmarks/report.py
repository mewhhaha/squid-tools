"""Generate Markdown from raw alternating pairs and censored counts."""
import collections
import json
from pathlib import Path
import random
import statistics as stats
import sys

HERE = Path(__file__).resolve().parent
run = json.loads(Path(sys.argv[1]).read_text())
usage = json.loads((HERE / "usage.json").read_text())
meta = run["meta"]
sizes = ["small", "medium", "large"]
tools = ["rg", "head", "tail", "cat", "wc", "nl", "cut"]
pairs = {k: v["pairs_us"] for k, v in run["cases"].items()}
primary_pairs = sum(map(len, pairs.values()))
if len(sys.argv) > 4:
    followup = json.loads(Path(sys.argv[4]).read_text())
    pairs["rg.fallback"].extend(followup["pairs_us"])
deltas = {k: [a - b for a, b in v] for k, v in pairs.items()}
typical = {k: stats.median(v) for k, v in deltas.items()}
# Delegation launches exactly the same program. Never credit a noisy speedup.
typical["rg.fallback"] = min(0, typical["rg.fallback"])


def weights(agent, tool):
    row = usage[agent][tool]
    n = sum(row["sample"].values())
    return {shape: row["calls"] * count / n for shape, count in row["sample"].items()}


def model(tool, size, agents):
    """Call weights, spread evenly across three queries in each search class."""
    result = collections.Counter()
    for agent in agents:
        for shape, n in weights(agent, tool).items():
            if tool == "rg":
                if shape == "other":
                    result["rg.fallback"] += n
                else:
                    for i in range(3):
                        result[f"rg.{size}.{shape}.{i}"] += n / 3
            elif shape == "pipe":
                result[f"{tool}.small.pipe"] += n
            elif shape == "file":
                result[f"{tool}.{size}.file"] += n
    return result


def estimate(m, values=typical):
    return sum(count * (min(values[key], 0) if key == "rg.fallback" else values[key])
               for key, count in m.items()) / 1e6


def signed(seconds):
    return f"{seconds:+,.1f}"


def row(*items):
    print("| " + " | ".join(map(str, items)) + " |")


def table(*items):
    row(*items)
    row("---", *["---:"] * (len(items) - 1))


def timed(label, keys):
    a, b = [stats.mean(stats.median(pair[i] for pair in pairs[k]) for k in keys)
            for i in range(2)]
    gain = stats.mean(stats.median(deltas[k]) for k in keys)
    row(label, f"{a / 1000:.3f}", f"{b / 1000:.3f}", f"{gain / 1000:+.3f}")


print("# Benchmark results\n")
print("Positive values mean time saved. Negative values mean extra time. "
      "The estimates use the recorded call mix and synthetic inputs. They do not measure historical session duration.\n")
print("## Estimated seconds saved across the recorded history\n")
table("Tool", "Recorded calls", "Modeled substitutions", "Small", "Medium", "Large")
totals = [0] * 3
for tool in tools:
    models = [model(tool, size, usage) for size in sizes]
    calls = sum(u[tool]["calls"] for u in usage.values())
    switched = sum(models[0].values()) - models[0]["rg.fallback"]
    values = list(map(estimate, models))
    totals = [x + y for x, y in zip(totals, values)]
    row(f"`{tool}`", f"{calls:,}", f"{switched:,.0f}", *map(signed, values))
row("All seven", "", "", *map(signed, totals))
print("\nOnly the `rg` row includes a measured shell guard and fallback. "
      "Other rows model direct path substitution for recognizable argument shapes, with zero cost assigned to unmatched calls. "
      "The combined scenario assumes serial execution. Pipeline stages can overlap.\n")
print("## What the optional rg function would change\n")
table("History", "Small", "Medium", "Large")
for agent in usage:
    row(agent, *(signed(estimate(model("rg", size, [agent]))) for size in sizes))
print()
m = model("rg", "small", usage)
fallback = m["rg.fallback"]
print(f"The function would delegate about {fallback:,.0f} calls to stock ripgrep. "
      f"The model counts a fallback penalty but ignores any apparent speedup from calling the same binary "
      f"({signed(fallback * typical['rg.fallback'] / 1e6)} s total).\n")
rng = random.Random(1837)
ranges = []
for size in sizes:
    m = model("rg", size, usage)
    reps = [estimate(m, {k: stats.median(rng.choices(deltas[k], k=len(deltas[k]))) for k in m})
            for _ in range(1000)]
    q = stats.quantiles(reps, n=40)
    ranges.append(f"{size} {q[0]:+.0f} to {q[-1]:+.0f} s")
print("Resampling timing pairs within each search case gives approximate 95% intervals of "
      + ", ".join(ranges) + ". These cover timing scatter only. They assume independent pairs and a fixed workload mix.\n")
print("## Measured wall time in milliseconds\n")
print("Each column uses medians. The savings column uses the median **paired** difference, "
      "so subtracting the first two columns may give a different number. "
      "Search classes average three query medians.\n")
table("Search", "Stock", "Squid Tools", "Saved")
for size in sizes:
    for group in ("literal", "alternation", "regex"):
        timed(f"{size} {group}", [f"rg.{size}.{group}.{i}" for i in range(3)])
for name, label in [("tree", "Recursive matches"), ("files", "File list with glob"),
                    ("count", "Recursive counts"), ("list", "Matching paths"),
                    ("fallback", "Delegate -F to stock")]:
    timed(label, ["rg." + name])
print()
table("Utility", "Stock", "Squid Tools", "Saved")
for tool in tools[1:]:
    for size in sizes:
        timed(f"`{tool}` {size}", [f"{tool}.{size}.file"])
    timed(f"`{tool}` pipe", [f"{tool}.small.pipe"])
print("\n## Run details\n")
print(f"{meta['cpu']} · {meta['platform']}\n")
print(" · ".join(meta["versions"].values()) + "\n")
print(f"One-minute system load went from {meta['load_start'][0]:.1f} to {meta['load_end'][0]:.1f}. "
      f"Across {len(pairs)} cases, {primary_pairs:,} pairs were timed after four warm-up pairs per case. "
      f"The three file sizes were {meta['source_bytes']:,}, {meta['source_bytes'] * 16:,} and {meta['source_bytes'] * 512:,} bytes.\n")
if len(sys.argv) > 4:
    print(f"The first {meta['rounds']*3} fallback pairs were noisy. The report pools them with "
          f"[{len(followup['pairs_us']):,} additional pairs](fallback.json) from the same command. "
          "Each extra 0.1 ms of delegation cost reduces estimated savings by "
          f"{fallback / 1e4:.1f} seconds.\n")
print("[Method and limitations](README.md) · [Raw timings](results.json) · [Aggregate usage](usage.json)")

if len(sys.argv) > 2:
    project = json.loads(Path(sys.argv[2]).read_text())
    pairs.update({k: v["pairs_us"] for k, v in project["cases"].items()})
    deltas.update({k: [a - b for a, b in v] for k, v in pairs.items()})
    typical.update({k: stats.median(deltas[k]) for k in project["cases"]})
    print("\n## Squid project cross-check\n")
    print(f"Squid `{project['revision'][:10]}` with 100 pairs per single-file query and 40 per "
          "compiler tree query. Times are in milliseconds.\n")
    table("Search", "Stock", "Squid Tools", "Saved")
    for group in ("literal", "alternation", "regex"):
        timed("Standard library " + group, [f"rg.project.{group}.{i}" for i in range(3)])
    for group in ("tree", "glob", "regex"):
        timed("Compiler " + group, ["compiler." + group])
    m = model("rg", "project", usage)
    direct = estimate({k:v for k,v in m.items() if k != "rg.fallback"})
    print(f"\nThe selected file searches alone save an estimated {direct:.1f} seconds. "
          f"Using these three files for the alias model gives "
          f"{estimate(m):+.1f} seconds across the recorded history after delegation. "
          "Directory searches are excluded because the function delegates them. "
          "[Project timings](project.json)")

# Optionally render the middle scenario with a common, centered zero axis.
if len(sys.argv) > 3:
    gains = {t: estimate(model(t, "medium", usage)) for t in tools}
    scale = 246 / max(1, max(map(abs, gains.values())))
    chart = ['<svg xmlns="http://www.w3.org/2000/svg" width="840" height="424" '
             'viewBox="0 0 840 424" font-family="system-ui,sans-serif" fill="#243f42">',
             '<title>Estimated seconds saved by replacing compatible commands</title>',
             '<rect width="840" height="424" rx="14" fill="#fff9ee"/>',
             '<text x="32" y="42" font-size="24" font-weight="700">Estimated time saved by tool</text>',
             '<text x="32" y="71" font-size="15">Across 4,478 recorded sessions, assuming '
             f'{meta["source_bytes"] * 16:,}-byte files and {meta["source_bytes"]:,}-byte pipes</text>',
             '<g font-size="14" font-weight="600">',
             '<text x="438" y="107" text-anchor="end" fill="#a6442e">Extra time</text>',
             '<text x="462" y="107" fill="#11665e">Time saved</text></g>',
             '<path d="M450 118V390" stroke="#607774"/>']
    for i, (tool, gain) in enumerate(sorted(gains.items(), key=lambda t: -t[1])):
        y = 134 + i * 39
        dx = gain * scale
        color, align, pad = ("#197970", "start", 9) if dx >= 0 else ("#c05940", "end", -9)
        chart.extend([
            f'<text x="32" y="{y+6}" font-family="monospace" font-size="18">{tool}</text>',
            f'<rect x="{450+min(dx, 0):.2f}" y="{y-10}" width="{abs(dx):.2f}" '
            f'height="20" rx="3" fill="{color}"/>',
            f'<text x="{450+dx+pad:.2f}" y="{y+5}" font-size="16" '
            f'text-anchor="{align}">{gain:+.1f} s</text>'])
    chart.append("</svg>")
    Path(sys.argv[3]).write_text("\n".join(chart) + "\n")
