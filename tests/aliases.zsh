# Use a marker binary to check dispatch independently of matching.
set -eu
source ./aliases.zsh
[[ $(rg -n 'header|open_line' src/tools.sq) == "$(command rg -n 'header|open_line' src/tools.sq)" ]]
SQUID_TOOLS_RG=/usr/bin/echo
[[ $(rg -n needle src/tools.sq) == 'needle src/tools.sq' ]]
[[ $(rg needle src/tools.sq) == 'needle src/tools.sq' ]]
[[ $(rg --version) == ripgrep* ]]
[[ $(rg -F header src/tools.sq) == "$(command rg -F header src/tools.sq)" ]]
[[ $(rg -n header src | sort) == "$(command rg -n header src | sort)" ]]
[[ $(RIPGREP_CONFIG_PATH=/dev/null rg header src/tools.sq) == "$(command rg header src/tools.sq)" ]]
