# Load prefixed bash builtins (`sq_*`). aliases.bash opts in to the stock names.
_squid_tools_load_bash_prefixed() {
    local src="${BASH_SOURCE[0]}"
    local dir="${src%/*}"
    [[ "$dir" == "$src" ]] && dir="."
    if [[ -d "$dir/build/modules" ]]; then
        dir="$dir/build/modules"
    else
        dir="$dir/modules"
    fi
    if [[ ! -f "$dir/sqcore_bash.so" || ! -f "$dir/sqsearch_bash.so" ]]; then
        return 1
    fi
    enable -f "$dir/sqcore_bash.so" sq_cat sq_head sq_tail sq_cut sq_nl sq_wc sq_sed &&
        enable -f "$dir/sqsearch_bash.so" sq_rg sq_grep
}
_squid_tools_load_bash_prefixed
unset -f _squid_tools_load_bash_prefixed
