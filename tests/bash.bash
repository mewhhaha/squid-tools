# Exercise GNU Bash loadable builtins, BASH_ENV, temporary env, forks, and unload.
set -euo pipefail
unset SQUID_TOOLS_DISABLE BASH_ENV
source ./aliases.bash
source ./builtins.bash
for tool in cat head tail cut nl wc sed rg grep; do
    [[ $(type -t "$tool") == builtin ]]
    [[ $(type -t "sq_$tool") == builtin ]]
done

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
file="$work/sample.sq"
big="$work/big.sq"
printf 'alpha\nbeta\ngamma\n' > "$file"
python3 -c 'import sys; open(sys.argv[1], "wb").write(b"alpha one\nbeta two\n" * 60000)' "$big"

# Basic native calls + delegation + temporary env vars.
[[ $(sed -n 2p "$file") == beta ]]
[[ $(grep -n beta "$file") == 2:beta ]]
[[ $(rg -n gamma "$file") == 3:gamma ]]
[[ $(wc -l "$big") == "120000 $big" ]]
[[ $(SQUID_TOOLS_CACHE=0 wc -l "$big") == "120000 $big" ]]
SQUID_TOOLS_CACHE=0 cut -b1-5 "$big" >/dev/null
SQUID_TOOLS_CACHE=0 nl -ba "$big" >/dev/null
sed -n 50000,50002p "$big" >/dev/null
rg -n open_line src >/dev/null
grep -rn open_line src >/dev/null
sed --version >/dev/null
grep --version >/dev/null
rg --version >/dev/null

# Temporary per-command env var reaches delegated original too.
printf 'ONE\n' > "$work/case.txt"
printf '%s\n' '--ignore-case' > "$work/rg.cfg"
[[ $(RIPGREP_CONFIG_PATH="$work/rg.cfg" rg one "$work/case.txt") == ONE ]]

# Fork subshells and pipelines after both persistent worker pools are warm.
( SQUID_TOOLS_CACHE=0 wc -l "$big" >/dev/null )
( SQUID_TOOLS_CACHE=0 nl -ba "$big" >/dev/null )
( rg -n open_line src >/dev/null )
( grep -rn open_line src >/dev/null )
rg -n open_line src | head -n 5 >/dev/null
grep -rn open_line src | head -n 5 >/dev/null
printf 'a\nb\n' | grep -v a | sed -n 1p | grep -qx b

# Parent pools remain healthy after forks.
[[ $(SQUID_TOOLS_CACHE=0 wc -l "$big") == "120000 $big" ]]
rg -n open_line src >/dev/null
grep -rn open_line src >/dev/null

# BASH_ENV auto-loads in non-interactive bash; SQUID_TOOLS_DISABLE=1 bypasses.
[[ $(BASH_ENV="$PWD/aliases.bash" bash --noprofile --norc -c 'type -t rg; type -t sed; type -t grep') == $'builtin\nbuiltin\nbuiltin' ]]
[[ $(BASH_ENV="$PWD/aliases.bash" SQUID_TOOLS_DISABLE=1 bash --noprofile --norc -c 'type -t rg') == file ]]

# Clean unload and reload.
enable -d cat head tail cut nl wc sed sq_cat sq_head sq_tail sq_cut sq_nl sq_wc sq_sed
enable -d rg grep sq_rg sq_grep
unset _SQUID_TOOLS_BASH_LOADED
source ./aliases.bash
rg -n open_line src >/dev/null
echo 'bash module, fork, BASH_ENV and unload checks passed'
