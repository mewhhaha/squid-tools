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
for tool in 'nl -ba' 'cut -b1-10' 'wc -l' 'rg -n match'; do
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
print 'same-shell edit and fallback checks passed'
