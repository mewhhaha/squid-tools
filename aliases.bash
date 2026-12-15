# Opt in to the original command names as GNU Bash loadable builtins.
# Safe to source from ~/.bashrc or BASH_ENV (set SQUID_TOOLS_DISABLE=1 to bypass).
if [[ -n "${SQUID_TOOLS_DISABLE-}" ]]; then
    return 0 2>/dev/null || exit 0
fi
if [[ -z "${_SQUID_TOOLS_BASH_LOADED-}" ]]; then
    _squid_tools_load_bash() {
        local src="${BASH_SOURCE[0]}"
        local dir="${src%/*}"
        [[ "$dir" == "$src" ]] && dir="."
        if [[ -d "$dir/build/modules" ]]; then
            dir="$dir/build/modules"
        else
            dir="$dir/modules"
        fi
        if [[ ! -f "$dir/sqcore_bash.so" || ! -f "$dir/sqsearch_bash.so" ]]; then
            return 0
        fi
        if enable -f "$dir/sqcore_bash.so" cat head tail cut nl wc sed 2>/dev/null &&
           enable -f "$dir/sqsearch_bash.so" rg grep 2>/dev/null; then
            _SQUID_TOOLS_BASH_LOADED=1
        fi
    }
    _squid_tools_load_bash
    unset -f _squid_tools_load_bash
fi
