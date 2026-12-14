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
done
print 'zsh state and recovery checks passed'
