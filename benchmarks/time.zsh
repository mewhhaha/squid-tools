# Rotate the starting command in a persistent shell. Each output row
# contains the elapsed microseconds in the original command order.
set -eu
zmodload zsh/datetime
root=${0:A:h:h}
mode=$1
rounds=$2
stock=$3
candidate=$4
expected=$5
shift 5
typeset -a bins elapsed
bins=("$stock" "$candidate")
if [[ $mode == guard ]]; then
    source "$root/aliases.zsh"
    bins[2]=rg
elif [[ $mode == pipe ]]; then
    payload="$(< "$root/benchmarks/fixtures/source.sq")"
fi
if [[ -n ${SQ_BENCH_MODULE-} ]]; then
    source "$root/builtins.zsh"
    bins[2]=$candidate
    bins+=("$SQ_BENCH_MODULE")
    if [[ -n ${SQ_BENCH_BASE-} ]]; then
        bins+=("$SQ_BENCH_BASE")
    fi
fi
original_pattern=${2-}
typeset -F 9 start
for ((i = -4; i < rounds; ++i)); do
    if [[ -n ${SQ_BENCH_ALTERNATE-} ]]; then
        if (( i & 1 )); then
            argv[2]=$SQ_BENCH_ALTERNATE
        else
            argv[2]=$original_pattern
        fi
    fi
    for ((j = 0; j < $#bins; ++j)); do
        idx=$(( 1 + ((i + j + 4) % $#bins) ))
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
        print -r -- "${(j: :)elapsed}"
    fi
done
