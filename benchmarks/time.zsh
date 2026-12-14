# A fresh process per command, with the same persistent shell on both sides.
# Each output row is a stock/candidate pair in microseconds.
set -eu
zmodload zsh/datetime
root=${0:A:h:h}
mode=$1
rounds=$2
stock=$3
candidate=$4
expected=$5
shift 5
if [[ $mode == guard ]]; then
    source "$root/aliases.zsh"
    candidate=rg
fi
if [[ $mode == pipe ]]; then
    payload="$(< "$root/src/tools.sq")"
fi
typeset -a bins elapsed
bins=("$stock" "$candidate")
typeset -F 9 start
for ((i = -4; i < rounds; ++i)); do
    for j in 0 1; do
        idx=$(( 1 + ((i + j) & 1) ))
        cmd=$bins[idx]
        rc=0
        start=$EPOCHREALTIME
        if [[ $mode == pipe ]]; then
            print -r -- "$payload" | "$cmd" "$@" >/dev/null || rc=$?
        else
            "$cmd" "$@" >/dev/null || rc=$?
        fi
        elapsed[idx]=$(( (EPOCHREALTIME - start) * 1000000 ))
        if (( rc != expected )); then
            print -u2 "Unexpected exit status $rc for $cmd"
            exit 1
        fi
    done
    if (( i >= 0 )); then
        printf '%.1f %.1f\n' $elapsed[1] $elapsed[2]
    fi
done
