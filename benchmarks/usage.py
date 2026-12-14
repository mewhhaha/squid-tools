"""Optional, local analysis. Only aggregate command shapes leave this process.

Requires the owner's private agent-cli-stats checkout. Never execute commands
from history, save arguments, or inspect the files they refer to.
"""
import collections
import json
from pathlib import Path
import re
import shlex
import sqlite3
import sys

stats = Path(sys.argv[1])
sys.path.insert(0, str(stats / "scripts"))
import collect

tools = {"rg", "head", "tail", "cat", "wc", "nl", "cut"}
extensions = re.compile(r"\.(?:sq|goose|rs|c|h|cpp|md|py|js|ts|tsx|toml|json|txt|zig|blot|bend|sh|css|html|yaml|yml)$")


def kind(tool, args, piped):
    if tool == "rg":
        if args[:1] == ["-n"]:
            args = args[1:]
        if len(args) != 2 or any(a.startswith("-") for a in args):
            return "other"
        pat, path = args
        if not extensions.search(path) or "\n" in pat:
            return "other"
        words = pat.split("|")
        if len(words) <= 8 and all(0 < len(w.encode()) <= 255 and
                                   not set(w).intersection(r"\.^$*+?()[]{}") for w in words):
            return "literal" if len(words) == 1 else "alternation"
        return "regex"
    if tool in {"head", "tail"}:
        if args[:1] == ["-n"] and len(args) >= 2 and args[1].isdigit():
            args = args[2:]
        elif args and re.fullmatch(r"-n?\d+", args[0]):
            args = args[1:]
    if tool == "wc":
        if args[:1] != ["-l"]:
            return "other"
        args = args[1:]
    if tool == "nl" and args[:1] == ["-ba"]:
        args = args[1:]
    if tool == "cut":
        if not args:
            return "other"
        if re.fullmatch(r"-[bc]\d+(-\d*)?", args[0]):
            args = args[1:]
        elif args[0] in ("-b", "-c") and len(args) >= 2 and re.fullmatch(r"\d+(-\d*)?", args[1]):
            args = args[2:]
        else:
            return "other"
    if not args and piped:
        return "pipe"
    if len(args) == 1 and not args[0].startswith("-") and extensions.search(args[0]):
        return "file"
    return "other"


shapes = collections.defaultdict(collections.Counter)


def record(raw):
    script = collect.strip_heredocs(collect.unwrap_outer_shell(raw))
    for pipe in collect.split_statements_and_pipes(script):
        for i, stage in enumerate(pipe):
            name, _ = collect.parse_stage_cli(stage)
            if name not in tools:
                continue
            category = "other"
            try:
                tokens = shlex.split(stage)
                if tokens and tokens[0] == name and not any(x in stage for x in ("$", "`", ">", "<")):
                    category = kind(name, tokens[1:], i > 0)
            except ValueError:
                pass
            shapes[name][category] += 1


class Shapes(collect.AgentAccumulator):
    def record_shell(self, raw_cmd, duration_ms):
        record(raw_cmd)


def codex():
    db = Path.home() / ".codex/thread_history_1.sqlite"
    with sqlite3.connect(f"file:{db}?mode=ro", uri=True) as conn:
        for (cmd,) in conn.execute("SELECT json_extract(item_json, '$.command') FROM thread_items "
                                   "WHERE rowid%40 = 7 AND item_type='commandExecution'"):
            if cmd:
                record(cmd)


collect.AgentAccumulator = Shapes
summary = json.loads((stats / "data/summary.json").read_text())
result = {}
for name, collect_agent in [("codex", codex), ("claude-code", collect.collect_claude),
                            ("agy", collect.collect_agy)]:
    shapes.clear()
    collect_agent()
    tools_by_name = {t["cli"]: t for t in summary["agents"][name]["tools"]}
    result[name] = {}
    for tool in sorted(tools):
        entry = tools_by_name.get(tool, {})
        result[name][tool] = {
            "calls": entry.get("calls", 0),
            "attributed_timed_calls": entry.get("attributed_timed_calls", 0),
            "total_ms": entry.get("total_ms", 0),
            "sample": dict(shapes[tool]),
        }
    print(name, result[name], file=sys.stderr, flush=True)
print(json.dumps(result, indent=2, sort_keys=True))
