# Load prefixed commands in this shell only, without modifying module_path
# for other modules. The optional alias file can use these when loaded.
() {
    emulate -L zsh
    local -a module_path=("$1" $module_path)
    if [[ $ZSH_VERSION != 5.9.2 || ! -f $1/sqcore.so || ! -f $1/sqsearch.so ]]; then
        print -u2 'Squid Tools requires zsh 5.9.2 and make modules'
        return 1
    fi
    zmodload sqcore && zmodload sqsearch
} "${${(%):-%x}:A:h}/build/modules"
