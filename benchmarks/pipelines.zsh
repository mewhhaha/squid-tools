# Single text file, with matches. See README for the limits of these rewrites.
set -eu
export LC_ALL=C
unset RIPGREP_CONFIG_PATH POSIXLY_CORRECT
zmodload zsh/datetime
source ./builtins.zsh
work=$(mktemp -d)
trap 'rm -f -- "$work/medium.sq" "$work/reference" "$work/check"; rmdir "$work"' EXIT
file=$work/medium.sq
repeat 16; do command cat benchmarks/fixtures/source.sq; done > "$file"

head_pipe() { command rg -n return "$file" | command head -n 40 }
head_builtins() { sq-rg -n return "$file" | sq-head -n 40 }
head_stock() { command rg -n -m 40 return "$file" }
head_single() { sq-rg -n -m 40 return "$file" }
count_pipe() { command rg return "$file" | command wc -l }
count_builtins() { sq-rg return "$file" | sq-wc -l }
count_stock() { command rg -c return "$file" }
count_single() { sq-rg -c return "$file" }

typeset -F 9 start
typeset -a elapsed
print 'case,stock_pipe_us,builtin_pipe_us,stock_single_us,builtin_single_us'
for group in head count; do
    cmds=("${group}_pipe" "${group}_builtins" "${group}_stock" "${group}_single")
    "$cmds[1]" > "$work/reference"
    for cmd in "$cmds[@]"; do
        "$cmd" > "$work/check"
        cmp "$work/reference" "$work/check"
    done
    for ((i = -4; i < 40; ++i)); do
        for j in 0 1 2 3; do
            idx=$((1 + ((i + j + 4) % 4)))
            start=$EPOCHREALTIME
            "$cmds[idx]" > /dev/null
            elapsed[idx]=$(( (EPOCHREALTIME - start) * 1000000 ))
        done
        if (( i >= 0 )); then
            printf '%s,%.1f,%.1f,%.1f,%.1f\n' "$group" "$elapsed[@]"
        fi
    done
done
