"""Measure delegation separately when load obscures the shell overhead."""
import json
import os
from pathlib import Path
import tempfile

from run import ROOT, HERE, measure

load = os.getloadavg()
pairs = []
with tempfile.TemporaryDirectory(dir="build") as directory:
    path = Path(directory) / "small.sq"
    path.write_bytes((HERE / "fixtures/source.sq").read_bytes())
    for i in range(10):
        row = measure(f"fallback.{i}", "rg", ["-C1", "left", path], 200, "fallback")
        pairs.extend(row["pairs_us"])

(ROOT / "build/fallback.json").write_text(json.dumps({
    "load_start": load, "load_end": os.getloadavg(), "pairs_us": pairs
}) + "\n")
