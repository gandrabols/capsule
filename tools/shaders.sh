cd /home/claude/ostrov/assets
for x in vs_full:vs_4_0 vs_quad:vs_4_0 ps_down:ps_4_0 ps_up:ps_4_0 ps_glass:ps_4_0; do OV="d3dcompiler_47=n,b" /tmp/w.sh /tmp/fxc.exe 'Z:\tmp\native_fxc.dll' glass.hlsl ${x%%:*} ${x##*:} ${x%%:*}.cso; done
