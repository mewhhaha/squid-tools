# Opt in to the original names in this shell. The module calls this
# function with the original argument list when a case needs stock.
function _squid_tools_original {
    emulate -L zsh
    command "$@"
}
source "${${(%):-%x}:A:h}/builtins.zsh" &&
    zmodload -F sqcore b:cat b:head b:tail b:cut b:nl b:wc b:sed &&
    zmodload -F sqsearch b:rg b:grep
