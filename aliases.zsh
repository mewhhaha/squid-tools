# Opt in for this zsh session. Keep the system rg on PATH as the fallback.
typeset -g SQUID_TOOLS_RG="${${(%):-%x}:A:h}/build/rg"
function rg {
    emulate -L zsh
    if [[ -x $SQUID_TOOLS_RG && ! -t 1 && -z ${RIPGREP_CONFIG_PATH-} &&
          ( $# == 2 || ( $# == 3 && $1 == -n ) ) &&
          $argv[-2] != -* && $argv[-2] != *$'\n'* &&
          $argv[-1] != -* && $argv[-1] == *.(sq|goose|rs|c|h|cpp|md|py|js|ts|tsx|toml|json|txt|zig|blot|bend|sh|css|html|yaml|yml) &&
          -f $argv[-1] && -r $argv[-1] ]]; then
        if (( $+builtins[sq-rg] )); then
            sq-rg "$@"
        else
            "$SQUID_TOOLS_RG" "$@"
        fi
    else
        command rg "$@"
    fi
}
