"""Check public command behavior, including diagnostics and fallback paths."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
MODULE = "--modules" in sys.argv
count = 0


def compare(tool, *args, data=b"", locale="C", **extra):
    global count
    env = dict(os.environ, LC_ALL=locale)
    env.pop("RIPGREP_CONFIG_PATH", None)
    env.pop("POSIXLY_CORRECT", None)
    env.update(extra)
    ref = shutil.which(tool)
    binary = ROOT / "build" / tool
    assert ref and not binary.samefile(ref)
    if MODULE:
        cmd = ["zsh", "-f", "-c", 'source "$0" && "$@"', ROOT / "aliases.zsh", tool]
    else:
        cmd = [binary]

    def run(prefix):
        p = subprocess.run([*prefix, *args], input=data, capture_output=True, timeout=6, env=env)
        return p.returncode, p.stdout, p.stderr

    a, b = run([tool]), run(cmd)
    if a != b:
        raise AssertionError((tool, args, locale, a[0], b[0], a[1][:100], b[1][:100],
                              a[2][:250], b[2][:250]))
    count += 1


with tempfile.TemporaryDirectory() as work:
    os.chdir(work)
    main = "input 🦑 ' $x ;.txt"
    data = "one\n\ntwo\n🍀αbc\nthree\nlast".encode()
    Path(main).write_bytes(data)
    Path("-n").write_bytes(data)
    Path("other").write_text("one two\nthree\n")
    Path("binary").write_bytes(b"abc\0\nabc\n")
    Path("utf16").write_bytes("abc\ndef\n".encode("utf-16"))
    for name in ("head", "tail", "cat", "cut", "nl", "wc", "rg"):
        for arg in ("--version", "--help", "--no-such-option"):
            compare(name, arg)
        flags = {"cut": ["-c", "1-4"], "rg": ["-n", "one"]}.get(name, [])
        compare(name, *flags, main)
        compare(name, *flags, main, "missing", "other")
        compare(name, *flags, "--", "-n")
        compare(name, *flags, data=data)
        compare(name, *flags, main, locale="C.UTF-8")
    for args in (["-n"], ["-A"], ["-s", "-b"], ["-u"], ["-vE"]):
        compare("cat", *args, main)
    for name in ("head", "tail"):
        for args in (["-2"], ["-n0"], ["-c3"], ["-n", "+2"], ["-n", "-2"], ["-n", "z"],
                     ["-n", "2K"], ["--lines=2"], ["-v"], ["-q", main], [main, "-n1"]):
            compare(name, *args, main)
    for args in (["-c1"], ["-c3-4"], ["-b1-"], ["-c", "2,4-"], ["-d", " ", "-f1"],
                 ["-b0"], ["-c2-1"], ["-f2", "-s"], ["-c1", "-b2"], ["-z", "-c2"]):
        compare("cut", *args, main, locale="C.UTF-8")
        compare("cut", *args, data=data)
    for args in ([], ["-l"], ["-c"], ["-wc"], ["-m"], ["-L"], ["-clw"], ["--words"]):
        compare("wc", *args, main, locale="C.UTF-8")
        compare("wc", *args, data=data)
    pages = b"start\n\\:\\:\\:\nh\n\\:\\:\nx\n\n\\:\nf\n\\:\\:\ny\n\\:"
    for args in ([], ["-ba"], ["-w2", "-s", " "], ["-v4"], ["-p"], ["-bn"]):
        compare("nl", *args, data=pages)
    for offset in range(7):
        compare("nl", "-ba", data=b"x" * (32767-offset) + b"\n" + pages[6:])
    for args in (["one"], ["-n", "o|e"], ["-i", "ONE"], ["-c", "two"], ["-w", "one"],
                 ["-m1", "one"], ["-A1", "one"], ["-F", "o.*"], ["["], ["-P", "(?=two)"],
                 ["-o", "o"], ["-e", "one", "-e", "two"], ["-N", "one"], ["-q", "miss"],
                 ["--color=always", "one"], ["-v", "one"], ["--count-matches", "e"]):
        compare("rg", *args, main)
    for pat in (r"\x0A", r"\x{A}", r"\u000a", r"\U0000000A", r"\x00"):
        compare("rg", "-n", pat, main)
    for file in ("binary", "utf16"):
        compare("rg", "-n", "abc", file)
    Path("config").write_text("--ignore-case\n")
    compare("rg", "ONE", main, RIPGREP_CONFIG_PATH=str(Path("config").absolute()))
    compare("rg", "-n", "one", "missing")
    compare("rg", "--sort", "path", "--files")
    compare("rg", "--sort", "path", "--files", ".")
    compare("rg", "--sort", "path", "one", ".")
print(f"{count} public command comparisons passed ({'zsh' if MODULE else 'CLI'})")
