"""Check public command behavior, including diagnostics and fallback paths."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
MODULE = "--modules" in sys.argv
BASH = "--bash" in sys.argv
count = 0


def compare(tool, *args, data=b"", locale="C", unordered=False, **extra):
    global count
    env = dict(os.environ, LC_ALL=locale)
    env.pop("RIPGREP_CONFIG_PATH", None)
    env.pop("GREP_OPTIONS", None)
    env.pop("POSIXLY_CORRECT", None)
    env.pop("BASH_ENV", None)
    env.update(extra)
    ref = shutil.which(tool)
    binary = ROOT / "build" / tool
    assert ref and not binary.samefile(ref)
    if MODULE:
        cmd = ["zsh", "-f", "-c", 'source "$0" && "$@"', ROOT / "aliases.zsh", tool]
    elif BASH:
        cmd = ["bash", "--noprofile", "--norc", "-c", 'source "$0" && "$@"', ROOT / "aliases.bash", tool]
    else:
        cmd = [binary]

    def run(prefix):
        p = subprocess.run([*prefix, *args], input=data, capture_output=True, timeout=6, env=env)
        out = sorted(p.stdout.splitlines()) if unordered else p.stdout
        return p.returncode, out, p.stderr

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
    for name in ("head", "tail", "cat", "cut", "nl", "wc", "sed", "rg", "grep"):
        for arg in ("--version", "--help", "--no-such-option"):
            compare(name, arg)
        flags = {"cut": ["-c", "1-4"], "sed": ["-n", "1,4p"],
                 "rg": ["-n", "one"], "grep": ["-n", "one"]}.get(name, [])
        compare(name, *flags, main)
        compare(name, *flags, main, "missing", "other", unordered=(name == "rg"))
        if name == "sed":
            compare(name, "-n", "-e", "1,4p", "--", "-n")
        else:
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
    for args in (["-n", "2p"], ["-n", "2,4p"], ["-n", "2,$p"], ["-n", "1,+2p"],
                 ["-n", "1,6p;6q"], ["-n", "0,2p"], ["-n", "4,2p"], ["s/one/ONE/"],
                 ["-n", "1,2p", "-i"]):
        compare("sed", *args, main)
        compare("sed", *args, main, locale="C.UTF-8")
        if args != ["-n", "1,2p", "-i"]:
            compare("sed", *args, data=data)
    for args in (["one"], ["-n", "o|e"], ["-En", "one|two"], ["-n", r"one\|two"],
                 ["-F", "o.*"], ["-i", "ONE"], ["-v", "one"], ["-vn", "two"],
                 ["-c", "two"], ["-c", "absent"], ["-l", "one"], ["-q", "miss"],
                 ["-w", "one"], ["-x", "one"], ["-m1", "one"], ["-m0", "one"],
                 ["-A1", "one"], ["-C1", "one"], ["-e", "one", "-e", "three"],
                 ["-H", "one"], ["-h", "one"], ["["], ["-E", "(?i)one"],
                 ["--color=always", "one"], ["-o", "o"]):
        compare("grep", *args, main)
        compare("grep", *args, main, locale="C.UTF-8")
    for args in (["-n", "one"], ["-v", "one"], ["-E", "one|two"], ["-c", "absent"],
                 ["-i", "ONE"], ["-w", "one"], ["-F", "🍀"]):
        compare("grep", *args, data=data)
        compare("grep", *args, data=data, locale="C.UTF-8")
    compare("grep", "-n", "abc", "binary")
    compare("grep", "-an", "abc", "binary")
    compare("grep", "-In", "abc", "binary")
    compare("grep", "-n", "abc", data=b"abc\n\0abc\n")
    compare("grep", "-n", "abc", data=b"abc\xff\n", locale="C.UTF-8")
    compare("grep", "-n", "one", main, "other")
    compare("grep", "-nh", "one", main, "other")
    compare("grep", "-rn", "one", ".", unordered=True)
    compare("grep", "ONE", main, GREP_OPTIONS="-i")
mode_label = "zsh" if MODULE else ("bash" if BASH else "CLI")
print(f"{count} public command comparisons passed ({mode_label})")
