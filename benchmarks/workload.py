"""Map anonymized command counts to benchmark cases."""
import collections
import json
from statistics import median
from pathlib import Path

usage = json.loads(Path(__file__).with_name("usage.json").read_text())


def weights(agent, tool):
    row = usage[agent][tool]
    n = sum(row["sample"].values())
    return {shape: row["calls"] * count / n for shape, count in row["sample"].items()}


def model(tool, size, agents):
    """Call weights, spread evenly across three queries in each search class."""
    result = collections.Counter()
    for agent in agents:
        for shape, n in weights(agent, tool).items():
            if tool in ("rg", "grep"):
                if shape == "other":
                    result[f"{tool}.fallback"] += n
                elif shape == "pipe":
                    result[f"{tool}.small.pipe"] += n
                else:
                    for i in range(3):
                        result[f"{tool}.{size}.{shape}.{i}"] += n / 3
            elif shape == "pipe":
                result[f"{tool}.small.pipe"] += n
            elif shape == "file":
                result[f"{tool}.{size}.file"] += n
    return result


def estimated_seconds(tool, size, samples, candidate=2, agents=usage):
    """Apply the paired timing difference to each sampled command shape."""
    total = 0.0
    for key, n in model(tool, size, agents).items():
        gain = median(row[0] - row[candidate] for row in samples[key])
        total += n * (min(gain, 0) if key.endswith(".fallback") else gain)
    return total / 1e6
