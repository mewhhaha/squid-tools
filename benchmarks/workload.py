"""Map anonymized command counts to benchmark cases."""
import collections
import json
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
