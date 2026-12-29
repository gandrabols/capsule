# HLSL -> .cso with Microsoft's own compiler (d3dcompiler_47.dll) under Wine: tools/shaders.sh <dir with fxc.exe and native_fxc.dll> <wine wrapper>
cd "$(dirname "$0")/../assets"
for x in vs_full:vs_4_0 vs_quad:vs_4_0 vs_pane:vs_4_0 ps_down:ps_4_0 ps_up:ps_4_0 ps_glass:ps_4_0 ps_pane:ps_4_0 ps_lens:ps_4_0 ps_copy:ps_4_0 ps_mix:ps_4_0 ps_ball:ps_4_0; do "$2" "$1/fxc.exe" "Z:${1//\//\\}\\native_fxc.dll" glass.hlsl ${x%%:*} ${x##*:} ${x%%:*}.cso; done
