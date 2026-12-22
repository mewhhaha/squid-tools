"""Black-box comparisons against the system's coreutils, in the C locale."""
import os
from pathlib import Path
import random
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build"
ENV = dict(os.environ, LC_ALL="C", PATH="/usr/bin:/bin")
ENV.pop("POSIXLY_CORRECT", None)
cases = 0


def candidate(tool, *args):
    if os.environ.get("SQUID_BUILTINS"):
        return ["zsh", "-f", "-c", 'source "$0" && "$@"', ROOT / "builtins.zsh", "sq-" + tool, *args]
    return [BIN / tool, *args]


def run(argv, data):
    return subprocess.run(argv, input=data, capture_output=True, env=ENV,
                          check=True, timeout=5).stdout


def compare(args, data):
    global cases
    expected = run(args, data)
    actual = run(candidate(*args), data)
    if expected != actual:
        pos = next((i for i, (x, y) in enumerate(zip(expected, actual))
                    if x != y), min(len(expected), len(actual)))
        raise AssertionError(f"{args} on {len(data)} bytes at {pos}: "
                             f"{expected[pos:pos+50]!r} != {actual[pos:pos+50]!r}")
    cases += 1


rng = random.Random(42)
samples = [
    b"", b"\n", b"a", b"one\ntwo\nthree\n", b"\n\nx\n  \n\t\nend",
    b"a\xa0b", b"a\x00b\xff\t\xc0\r\n\v\f x", "八🐙\nÄÖÜ".encode(),
    b"\n" * 32769, b"x" * 32767 + b"\n" + b"last\n",
    b"start\n" + b"x" * 100000 + b"\nlast",
    b"x" * 32768 + b"\n\na", b"1\n" + b"23\n" * 20000,
    rng.randbytes(110000),
]
commands = [
    "cat", "wc", "wc -l", "wc -w", "wc -c", "wc -cl",
    "head", "tail", "nl", "nl -ba", "cut -b1", "cut -b 3-",
    "head -3", "tail -3", "cut -c1-8", "cut -b 2-4", "cut -b 32765-32772",
    "sed -n 1p", "sed -n 2,4p", "sed -n 2,$p", "sed -n 1,+2p",
    "sed -n 1,2p;2q", "sed -n 2,5p;3q", "sed -ne 1,3p",
    *(f"{name} -n {n}" for name in ("head", "tail") for n in (0, 1, 2, 100000)),
]
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp) / "sample"
    for data in samples:
        path.write_bytes(data)
        for command in commands:
            compare(command.split(), data)
            compare([*command.split(), str(path)], b"")
    # Exercise full SIMD counters, parallel large-file paths, and an unfinished range across 128 KiB.
    path.write_bytes(b"\n" * 131073)
    compare(["wc", "-l", str(path)], b"")
    for lines in (15, 16, 17, 63, 64, 65, 131071, 131072, 131073):
        compare(["head", "-n", str(lines), str(path)], b"")
    # Stop on either side of a SIMD boundary, then start a second scan
    # at a nonzero offset. The last line has no terminator.
    for boundary in (15, 16, 17, 63, 64, 65):
        data = b"x" * (boundary - 1) + b"\n" + b"y\n" * 17 + b"last"
        compare(["head", "-n1"], data)
        compare(["sed", "-n", "2,9p"], data)
        compare(["sed", "-n", "18,19p"], data)
    path.write_bytes(b"x" * 131079 + b"\nlast")
    compare(["cut", "-b1-131075", str(path)], b"")
    compare(["tail", "-n2", str(path)], b"")
    compare(["head", "-n1", str(path)], b"")
    big = Path(tmp) / "big"
    big.write_bytes((b"alpha beta gamma\n\n" + b"0123456789" * 10 + b"\n") * 12000 + b"unterminated")
    compare(["wc", "-l", str(big)], b"")
    compare(["cut", "-b1-40", str(big)], b"")
    compare(["nl", str(big)], b"")
    compare(["nl", "-ba", str(big)], b"")
    compare(["sed", "-n", "1,40p", str(big)], b"")
    compare(["sed", "-n", "18000,18040p", str(big)], b"")
    compare(["sed", "-n", "35995,$p", str(big)], b"")
    # The last nonempty range can belong to an earlier worker.
    big.write_bytes(b"first\n" + b"x" * (4 << 20))
    compare(["cut", "-b1-64", str(big)], b"")
    compare(["cut", "-b5000000-", str(big)], b"")
    compare(["nl", "-ba", str(big)], b"")
    with big.open("ab") as dest:
        dest.write(b"\n")
    compare(["cut", "-b1-64", str(big)], b"")
    compare(["nl", str(big)], b"")
    big_delim = Path(tmp) / "big_delim"
    big_delim.write_bytes(b"line\n" * 60000 + b"\\:\\:\nbody\n" + b"line\n" * 60000)
    compare(["nl", "-ba", str(big_delim)], b"")
    # Check the transition out of the packed six-digit field, and
    # prefix cuts around SIMD, line, and block boundaries.
    compare(["nl", "-ba"], b"\n" * 1000001 + b"last")
    varied = b"".join(b"x" * rng.randrange(160) + b"\n" for _ in range(1500)) + b"last"
    for width in (31, 32, 33, 63, 64, 80, 32768):
        compare(["cut", "-b", f"1-{width}"], varied)
    compare(["cat", str(path), "-", str(path)], b"stdin")
    with path.open("ab") as dest:
        p = subprocess.run(candidate("cat", path), stdout=dest, stderr=subprocess.PIPE, timeout=3)
        assert p.returncode == 1 and p.stderr
    for args in ("cut", "cut -b0", "cut -b2-1", "head -n -3", "wc -z", "tail -n x",
                 "sed", "sed 1p", "sed -n 0,2p", "sed -n 3,1p", "sed -n s/a/b/"):
        # Test the raw Squid interface separately from GNU delegation.
        raw = candidate(*args.split()) if os.environ.get("SQUID_BUILTINS") else [BIN / "squid-tools", *args.split()]
        p = subprocess.run(raw, input=b"x",
                           capture_output=True, timeout=3)
        assert p.returncode == 2 and p.stderr, args
    if not os.environ.get("SQUID_BUILTINS"):
        assert run([BIN / "squid-tools", "wc", "-l"], b"x\ny") == b"1\n"
    # head must finish even while the writer keeps the pipe open.
    with subprocess.Popen(candidate("head", "-n1"), stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as p:
        p.stdin.write(b"only\n")
        p.stdin.flush()
        assert p.wait(timeout=3) == 0 and p.stdout.read() == b"only\n"
print(f"{cases} coreutils comparisons passed, plus usage and pipe checks")
