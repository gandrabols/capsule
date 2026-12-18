cd /home/claude/ostrov; rm -f /tmp/shot/*.bgra /tmp/shot/*.txt /tmp/shot/[0-9]*.png
cp target/x86_64-pc-windows-gnu/release/Ostrov.exe /tmp/Ostrov.exe
timeout 250 /tmp/w.sh /tmp/Ostrov.exe --shot 'Z:\tmp\shot' 'Z:\tmp\shot\bg.png' ${1:-1.5}; echo exit $?; cat /tmp/shot/log.txt
python3 - <<'P'
import glob,re
from PIL import Image
for f in sorted(glob.glob('/tmp/shot/*.bgra')):
    w,h=map(int,re.search(r'_(\d+)x(\d+)\.',f).groups()); b=open(f,'rb').read()
    im=Image.frombuffer('RGBA',(w,h),b,'raw','BGRA',0,1); bg=Image.open('/tmp/shot/bg.png').convert('RGB').resize((w,h))
    import numpy as np
    a=np.asarray(im).astype(float); o=np.clip(a[...,:3]+np.asarray(bg)*(1-a[...,3:]/255),0,255).astype('uint8')
    Image.fromarray(o).save(re.sub(r'_\d+x\d+\.bgra','.png',f))
P
ls /tmp/shot
