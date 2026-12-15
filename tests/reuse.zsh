# Exercise the exact same shell across same-size edits, flag changes and
# rewrites that leave the input to later blocks unchanged.
set -eu
source ./aliases.zsh
export LC_ALL=C
work=$(mktemp -d)
trap 'rm -f -- "$work"/{first,other,time,expected,result}; rmdir "$work"' EXIT
file=$work/first
function compare {
    local rc=0 expected=0
    command "$@" > "$work/expected" || expected=$?
    "$@" > "$work/result" || rc=$?
    (( rc == expected ))
    cmp "$work/expected" "$work/result"
}
function write_data {
    {
        print -rn -- "$1"
        repeat 5000; do print -r -- 'this line has a match'; done
    } > "$file"
}
write_data $'a\nb\n'
touch -r "$file" "$work/time"
for tool in 'nl -ba' 'cut -b1-10' 'wc -l' 'rg -n match' 'grep -n match'; do
    write_data $'a\nb\n'
    compare ${=tool} "$file"
    compare ${=tool} "$file"
    write_data $'abc\n'
    touch -r "$work/time" "$file"
    compare ${=tool} "$file"
done
cp "$file" "$work/other"
for opts in '-n' '-c' '-l' '-H' '-N' '-m2' '-n'; do
    compare rg "$opts" match "$file"
    compare rg "$opts" match "$work/other"
done
compare cut -b1-4 "$file"
compare cut -b2-7 "$file"
compare cut -b2-7 "$file"
compare nl "$file"
compare nl -ba "$file"
print -r -- 'short' > "$file"
compare nl -ba "$file"
compare rg -n match "$file"
# A late NUL or output larger than the staging budget must never produce
# a partial Squid result followed by the stock result.
write_data $'abc\n'
printf 'match\0\n' >> "$file"
compare rg -n match "$file"
command head -c 4300000 /dev/zero | tr '\0' 'x' > "$file"
compare rg x "$file"
# Fill the cache, then change only the incoming line number of block two.
# Replacing a small entry with a larger result must preserve its state key.
python3 - "$file" "$work/other" <<'PYDATA'
from pathlib import Path
import sys
a, b = map(Path, sys.argv[1:])
a.write_bytes(b"\n" * (6 * 1024 * 1024))
b.write_bytes(b"x\n" * 65536 + b"a\n" * 16000)
PYDATA
export SQUID_TOOLS_CACHE=0
wc -l "$file" >/dev/null
export SQUID_TOOLS_CACHE=1
wc -l "$file" >/dev/null
nl "$work/other" >/dev/null
python3 -c 'import sys; open(sys.argv[1], "r+b").write(b"\n" * 131072)' "$work/other"
compare nl "$work/other"
# Exercise parallel large-file paths across cache toggles and same-size edits.
export SQUID_TOOLS_CACHE=0
compare wc -l "$file"
compare cut -b1-10 "$work/other"
compare nl -ba "$work/other"
compare sed -n 40000,40020p "$work/other"
compare rg -n a "$work/other"
compare grep -n a "$work/other"
export SQUID_TOOLS_CACHE=1
compare wc -l "$file"
compare cut -b1-10 "$work/other"
print 'same-shell edit and fallback checks passed'
