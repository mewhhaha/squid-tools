set -eu
source ./aliases.zsh
for tool in cat head tail cut nl wc sed rg grep; do
    [[ $(whence -w "$tool") == "$tool: builtin" ]]
done
# Catch accidental benchmark delegation, including a genuine no-match.
function _squid_tools_original { return 99 }
for tool in cat head tail nl; do
    "$tool" src/tools.sq >/dev/null
done
wc -l src/tools.sq >/dev/null
LC_ALL=C cut -b1-80 src/tools.sq >/dev/null
sed -n 1,40p src/tools.sq >/dev/null
rg -n open_line src/tools.sq >/dev/null
rg -n absent_identifier src/tools.sq >/dev/null && exit 1
[[ $? == 1 ]]
rg --files src >/dev/null
grep -n open_line src/tools.sq >/dev/null
grep -n absent_identifier src/tools.sq >/dev/null && exit 1
[[ $? == 1 ]]
grep -rn open_line src >/dev/null
rg --version >/dev/null && exit 1
[[ $? == 99 ]]
grep --version >/dev/null && exit 1
[[ $? == 99 ]]
sed --version >/dev/null && exit 1
[[ $? == 99 ]]
cat --help >/dev/null && exit 1
[[ $? == 99 ]]
