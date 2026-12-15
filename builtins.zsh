# Load only prefixed commands here. aliases.zsh opts in to the stock names.
() {
    emulate -L zsh
    local dir=$1
    [[ -d $dir/build/modules ]] && dir=$dir/build/modules || dir=$dir/modules
    local -a module_path=("$dir" $module_path)
    if [[ $ZSH_VERSION != 5.9.2 || ! -f $dir/sqcore.so || ! -f $dir/sqsearch.so ]]; then
        print -u2 'Squid Tools requires zsh 5.9.2 and make modules'
        return 1
    fi
    zmodload -F sqcore b:sq-{cat,head,tail,cut,nl,wc,sed} && zmodload -F sqsearch b:sq-{rg,grep}
} "${${(%):-%x}:A:h}"
