import re,glob,os
from svgelements import SVG,Path,Shape,Move,Line,Close,CubicBezier,QuadraticBezier,Arc
D='/tmp/ic/package/icons/'
names="""house layout-grid timer settings search volume-2 volume-1 volume-x mic mic-off sun moon cloud cloud-rain cloud-snow cloud-sun cloud-moon cloud-fog cloud-lightning battery-charging battery-low scan lock folder file-text image film music archive app-window gamepad-2 plus x check copy clipboard trash-2 eye eye-off chevron-left chevron-right headphones inbox code map-pin palette list-checks bell rotate-ccw monitor activity contrast droplet pause arrow-down package calendar-days pin pin-off folder-plus grip-vertical wifi wifi-low wifi-off ethernet-port battery battery-medium battery-full chevron-up power bluetooth bluetooth-off log-out languages clipboard-paste arrow-right arrow-left download clapperboard audio-lines folder-search wand-sparkles keyboard users user-plus hand heart flame thumbs-up send message-circle smartphone laptop star pencil calculator""".split()
out=[]
def f(v): return f"{v:.3f}"
for n in names:
    s=SVG.parse(D+n+'.svg'); cmds=[]
    for e in s.elements():
        if not isinstance(e,Shape): continue
        p=abs(Path(e))
        for seg in p:
            if isinstance(seg,Move): cmds+=['0.',f(seg.end.x),f(seg.end.y)]
            elif isinstance(seg,Close): cmds+=['3.']
            elif isinstance(seg,Line): cmds+=['1.',f(seg.end.x),f(seg.end.y)]
            elif isinstance(seg,Arc):
                for c in seg.as_cubic_curves(): cmds+=['2.']+[f(v) for q in(c.control1,c.control2,c.end) for v in(q.x,q.y)]
            elif isinstance(seg,CubicBezier): cmds+=['2.']+[f(v) for q in(seg.control1,seg.control2,seg.end) for v in(q.x,q.y)]
            elif isinstance(seg,QuadraticBezier):
                a,b,c=seg.start,seg.control,seg.end
                c1=a+(b-a)*(2/3);c2=c+(b-c)*(2/3); cmds+=['2.']+[f(v) for q in(c1,c2,c) for v in(q.x,q.y)]
            else: raise Exception(type(seg))
    out.append((n.upper().replace('-','_'),cmds))
with open('src/icons.rs','w') as o:
    o.write("// Lucide icons (ISC License, lucide.dev). 0=move 1=line 2=cubic 3=close\npub type Icon=&'static [f32];\n")
    for n,c in out: o.write(f"pub static {n}: Icon=&[{','.join(c)}];\n")
