"""Render the README figures from the two checked-in aggregates."""
import json
from pathlib import Path
from statistics import median
from xml.sax.saxutils import escape

from workload import estimated_seconds, model, usage

HERE = Path(__file__).parent
INK, MUTED, TEAL, ORANGE, BLUE = "#17343a", "#476167", "#10786f", "#bd502e", "#425f9f"


def duration(seconds):
    if seconds < 0:
        return "−" + duration(-seconds)
    if seconds >= 3600:
        hours, minutes = divmod(round(seconds / 60), 60)
        return f"{hours}h {minutes:02}m"
    minutes, seconds = divmod(round(seconds), 60)
    return f"{minutes}m {seconds:02}s" if minutes else f"{seconds}s"


def figure(name, tools, columns, footer):
    height = 142 + 36 * len(tools)
    svg = [f'<svg xmlns="http://www.w3.org/2000/svg" width="960" height="{height}" '
           f'viewBox="0 0 960 {height}" role="img" aria-labelledby="heading">',
           f'<title id="heading">{escape(" and ".join(c[0] for c in columns))}</title>',
           f'<rect width="960" height="{height}" rx="14" fill="#fcf8ee"/>',
           '<g font-family="DejaVu Sans, sans-serif" fill="#17343a">']

    def label(x, y, value, size=17, color=INK, bold=False, anchor="start"):
        svg.append(f'<text x="{x}" y="{y}" text-anchor="{anchor}" font-size="{size}" '
                   f'font-weight="{700 if bold else 400}" fill="{color}">{escape(value)}</text>')

    def bar(x, y, width, color):
        svg.append(f'<rect x="{x:.2f}" y="{y}" width="{width:.2f}" height="15" fill="{color}"/>')

    for i, tool in enumerate(tools):
        label(23, 114 + 36 * i, tool, 18, bold=True)
    for x, (heading, values, fmt, color) in zip((92, 527), columns):
        label(x, 32, heading, 17, MUTED)
        label(x, 70, fmt(sum(values.values())), 31, color, True)
        low, high = min(0, *values.values()), max(0, *values.values())
        scale = 294 / (high - low or 1)
        for i, tool in enumerate(tools):
            y, value = 100 + 36 * i, values[tool]
            bar(x, y, 294, "#e5e6db")
            bar(x + (min(value, 0) - low) * scale, y, abs(value) * scale,
                color if value >= 0 else ORANGE)
            label(x + 406, y + 14, fmt(value), anchor="end")
    svg.append(f'<path d="M23 {height - 44} H935" stroke="#cdd4ce"/>')
    label(23, height - 16, footer, 16, MUTED)
    svg.append('</g></svg>')
    (HERE / name).write_text("\n".join(svg) + "\n", encoding="utf-8")


def count(n):
    return f"{n:,.0f}"


tools = sorted({tool for agent in usage.values() for tool in agent})
calls = {t: sum(a[t]["calls"] for a in usage.values()) for t in tools}
seconds = {t: sum(a[t]["total_ms"] for a in usage.values()) / 1000 for t in tools}
figure("history.svg", sorted(tools, key=calls.get, reverse=True), [
    ("Calls across 4,478 sessions", calls, count, TEAL),
    ("Time attributed in the study", seconds, duration, ORANGE),
], "Counts include every pipeline stage. Time includes waits and covers only commands with timings.")

run = json.loads((HERE / "speed.json").read_text())
samples = {k: v["samples_us"] for k, v in run["cases"].items()}
eligible = {t: sum(v for k, v in model(t, "medium", usage).items() if not k.endswith(".fallback"))
            for t in tools}
saved = {t: estimated_seconds(t, "medium", samples) for t in tools}
setup = median(run["meta"]["load_us"]) * 4478 / 1e6
figure("savings.svg", sorted(tools, key=saved.get, reverse=True), [
    ("Estimated calls handled by builtins", eligible, count, BLUE),
    ("Projected command time saved", saved, duration, TEAL),
], f"60 kB files, small pipes and serial calls. Loading the modules once per session costs another {setup:.1f}s.")
