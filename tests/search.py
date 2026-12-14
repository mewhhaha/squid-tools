"""Differential checks against ripgrep on text streams and directory trees."""
import os
from pathlib import Path
import random
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
RG = ROOT / "build/rg"
REF = shutil.which("rg")
assert REF and not RG.samefile(REF), "Put stock ripgrep on PATH"
ENV = dict(os.environ, LC_ALL="C")
ENV.pop("RIPGREP_CONFIG_PATH", None)
cases = 0


def check(args, data=None, expected=None):
    global cases
    def output(tool):
        cmd = [tool, *args]
        if tool == RG and os.environ.get("SQUID_BUILTINS"):
            cmd = ["zsh", "-f", "-c", 'source "$0" && sq-rg "$@"', ROOT / "builtins.zsh", *args]
        p = subprocess.run(cmd, input=data, capture_output=True, timeout=5,
                           stdin=subprocess.DEVNULL if data is None else None, env=ENV)
        if p.returncode > 1 and expected != 2:
            raise AssertionError((tool, args, p.returncode, p.stderr[:200]))
        return p.returncode, p.stdout

    baseline, candidate = output(REF), output(RG)
    assert baseline == candidate, (args, len(data or b""), baseline[0], candidate[0],
                                   baseline[1][:120], candidate[1][:120])
    if expected is not None:
        assert baseline[0] == expected
    cases += 1


rng = random.Random(109)
samples = [
    b"", b"\n", b"a", b"alpha\n\nother\nalpha\nbeta alpha\r\nalpha",
    b"a\n" * 32768, b"\xef\xbb\xbfalpha\r\nalpha\n",
    "🦑\nα β\nAlpha\talpha\n".encode(), b"alpha\xff\xfe\n",
    b"start\n" + b"x" * 32760 + b"alpha\n" + b"x" * 90000 + b"beta",
    b"z\n" * 16384 + b"alpha\n" + b"z\n" * 32766 + b"beta\n",
    b"".join(rng.choices([b"alpha", b"beta", b"a", b" ", b"\r", b"\n"], k=40000)),
]
patterns = [
    ["-n", "alpha"], ["-n", "alpha|beta|a"], ["-c", "a|a|a|a|a|a|a|a"],
    ["-n", "^a.*a$"], ["-in", "ALPHA"], ["-n", ""], ["-n", "🦑"],
    ["-F", "a|b"], ["-cn", "a"], ["-q", "beta"], ["-l", "a"],
    ["-Hn", "beta"], ["-m2", "-n", "a"], ["-e", "-z"], ["x" * 256],
]
with tempfile.TemporaryDirectory() as tmp:
    os.chdir(tmp)
    path = Path("sample.txt")
    for data in samples:
        path.write_bytes(data)
        for args in patterns:
            check(args, data)
            check([*args, str(path)])
    # Test every candidate lane, including the high bit of the combined mask.
    # A shorter alternative can still match at EOF beyond the last vector
    # position that's safe for the longest one.
    block = b"".join(b"." * offset + b"ababa" + b"." * 40 + b"\n" for offset in range(64))
    block += b"x" * 262143 + b"ababa\n" + b"y" * 255 + b"\na"
    path.write_bytes(block)
    for pattern in ("aba", "aba|ba", "abz|aba|ba", "aba|aba|ba|a", "y" * 255 + "|a"):
        check(["-n", pattern, str(path)])
    # Block scans must agree with line-by-line matching, including empty
    # records, escaped punctuation and end anchors on an unterminated line.
    path.write_bytes(b"foo\n\nbar\n[ab]\n" * 12000 + b"foo")
    for pattern in (r"^$", r"^foo$", r"foo\z", r"\Afoo", r"\[ab\]|foo", r"foo\s", r"\bbar\b"):
        check(["-n", pattern, str(path)])
    # Exercise required prefixes after the regex scanner warms up. Reject
    # false positives, retain alternate prefixes, and allow empty matches.
    large = b"unrelated line\n" * 10000 + b"parse_module_extra\nparse_module\ncheck_module\nALPHA\n"
    for pattern in (r"\b(check|parse)_module\b", "^parse_.*extra$", "optional|^$",
                    "(?i)alpha", "(check|parse)_module$", "parse_module|unrelated"):
        check(["-n", pattern], large)
    check(["-an", "alpha"], b"alpha\0alpha\n")
    check(["-n", "["], b"", expected=2)
    check(["-g", "[z-a]", "alpha", str(path)], expected=2)
    check(["alpha", "missing.txt"], expected=2)
    check(["alpha", "missing.txt", "sample.txt"], expected=2)
    Path(".git").mkdir()
    Path("src/nested").mkdir(parents=True)
    Path(".gitignore").write_text("excluded.sq\n")
    Path("src/.ignore").write_text("ignored.sq\n")
    Path("src/.rgignore").write_text("skipped.sq\n")
    for file in ("one.sq", "nested/two.sq", "other.txt", ".dot.sq",
                 "excluded.sq", "ignored.sq", "skipped.sq"):
        Path("src", file).write_text("alpha beta\nalpha\n")
    Path("src/binary").write_bytes(b"\0alpha\n")
    Path("src/link").symlink_to("one.sq")
    for flags in ([], ["--hidden"], ["--no-ignore"], ["-g", "*.sq"],
                  ["--glob", "!nested/**"], ["-g*.txt"]):
        for args in (["--files"], ["-n", "alpha"], ["-l", "alpha"], ["-c", "alpha|beta"]):
            check(["--sort", "path", *flags, *args, "src"])
    check(["--sort", "path", "--files"])
    check(["--sort", "path", "-n", "alpha"])
    check(["--sort", "path", "-n", "alpha", "src/one.sq", "src/other.txt"])
    check(["--sort", "path", "-n", "alpha", "-", "src/other.txt"], b"alpha\n")
print(f"{cases} ripgrep comparisons passed")
