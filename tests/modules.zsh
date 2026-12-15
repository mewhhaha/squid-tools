# Exercise state transitions in a single long-lived process.
set -eu
source ./builtins.zsh
source ./aliases.zsh
work=$(mktemp -d)
trap 'rm -- "$work/input.sq" "$work/out" "$work/🦑"; rmdir "$work"' EXIT
file=$work/input.sq
out=$work/out
print 'test' > "$work/🦑"
sq-cat "$work/🦑" > "$out"
[[ $(<"$out") == test ]]
print -rl alpha beta > "$file"
sq-rg -n alpha "$file" > "$out"
[[ $(<"$out") == 1:alpha ]]
print -rl beta alpha > "$file"
rg -n alpha "$file" > "$out"
[[ $(<"$out") == 2:alpha ]]
sq-rg -i ALPHA "$file" > "$out"
[[ $(<"$out") == alpha ]]
sq-rg ALPHA "$file" > "$out" && exit 1
[[ ! -s "$out" ]]
sq-rg -n '^beta$' "$file" > "$out"
[[ $(<"$out") == 1:beta ]]
sq-rg -F '^beta$' "$file" > "$out" && exit 1
sq-rg --help >/dev/null
sq-cat --help >/dev/null
sq-rg '[' "$file" 2>/dev/null && exit 1
sq-wc -z "$file" 2>/dev/null && exit 1
sq-cat "$work/missing" 2>"$out" && exit 1
[[ $(<"$out") == *missing* ]]
print -rl first second | sq-tail -1 > "$out"
[[ $(<"$out") == second ]]
print -rl third fourth | sq-rg -n third > "$out"
[[ $(<"$out") == 1:third ]]
sq-cat "$file" >/dev/full 2>/dev/null && exit 1
repeat 3; do
    sq-head -1 "$file" > "$out"
    [[ $(<"$out") == beta ]]
    sq-tail -1 "$file" > "$out"
    [[ $(<"$out") == alpha ]]
    sq-nl -ba "$file" > "$out"
    [[ $(<"$out") == "$(command nl -ba "$file")" ]]
    sq-wc -l "$file" > "$out"
    [[ $(<"$out") == "2 $file" ]]
    sq-cut -c2-3 "$file" > "$out"
    [[ $(<"$out") == $'et\nlp' ]]
    sq-sed -n 2p "$file" > "$out"
    [[ $(<"$out") == alpha ]]
    sq-grep -n alpha "$file" > "$out"
    [[ $(<"$out") == 2:alpha ]]
done
# Warm up both persistent worker pools, then exercise subshell forks,
# pipelines, subsequent parent calls, and clean module unload/reload.
big=$work/big.sq
python3 - "$big" <<'PYBIG'
from pathlib import Path
import sys
Path(sys.argv[1]).write_bytes((b"alpha one\nbeta two\n" * 60000))
PYBIG
SQUID_TOOLS_CACHE=0 wc -l "$big" > "$out"
[[ $(<"$out") == "120000 $big" ]]
SQUID_TOOLS_CACHE=0 cut -b1-5 "$big" >/dev/null
SQUID_TOOLS_CACHE=0 nl -ba "$big" >/dev/null
sed -n 50000,50002p "$big" > "$out"
[[ $(<"$out") == "$(command sed -n 50000,50002p "$big")" ]]
rg -n open_line src >/dev/null
grep -rn open_line src >/dev/null
SQUID_TOOLS_CACHE=0 rg -n alpha "$big" >/dev/null
SQUID_TOOLS_CACHE=0 grep -n alpha "$big" >/dev/null
( SQUID_TOOLS_CACHE=0 wc -l "$big" >/dev/null )
( SQUID_TOOLS_CACHE=0 nl -ba "$big" >/dev/null )
( rg -n open_line src >/dev/null )
( grep -rn open_line src >/dev/null )
rg -n open_line src | head -n 5 >/dev/null
grep -rn open_line src | head -n 5 >/dev/null
SQUID_TOOLS_CACHE=0 wc -l "$big" > "$out"
[[ $(<"$out") == "120000 $big" ]]
rg -n open_line src >/dev/null
grep -rn open_line src >/dev/null
zmodload -u sqsearch sqcore
source ./aliases.zsh
rg -n open_line src >/dev/null
rm -f -- "$big"
print 'zsh state and recovery checks passed'
