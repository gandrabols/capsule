from PIL import Image,ImageDraw,ImageFont,ImageFilter
import math,random
import numpy as np
W,H=1350,870
y,x=np.mgrid[0:H,0:W]/np.array([H,W])[:,None,None]
def blob(cx,cy,r,c): d=np.exp(-((x-cx)**2*2.4+(y-cy)**2)/r**2); return d[...,None]*np.array(c)
im=np.array([24,40,86])+blob(.15,.1,.5,[230,90,60])+blob(.8,.2,.45,[60,170,200])+blob(.5,.9,.5,[190,60,170])+blob(.5,-.1,.25,[250,180,80])
im=Image.fromarray(np.clip(im,0,255).astype('uint8')); d=ImageDraw.Draw(im)
f=ImageFont.truetype('/usr/share/fonts/opentype/inter/Inter-Medium.otf',20)
d.rounded_rectangle((90,16,1260,840),14,fill=(246,247,250)); d.rounded_rectangle((90,16,1260,64),14,fill=(222,226,234))
for i in range(5): d.rounded_rectangle((110+i*210,24,300+i*210,62),10,fill=(255,255,255) if i==1 else (206,212,224)); d.text((130+i*210,32),['Почта','Видео — Ютуб','Новости','Документы','Карта'][i],font=f,fill=(50,54,66))
random.seed(3)
for r in range(3):
  for c in range(4):
    X,Y=120+c*285,96+r*240; col=tuple(random.randint(60,235) for _ in range(3)); d.rounded_rectangle((X,Y,X+262,Y+148),12,fill=col); d.ellipse((X+90,Y+30,X+180,Y+120),fill=tuple(255-v for v in col)); d.text((X,Y+160),'Название ролика про',font=f,fill=(30,32,40)); d.text((X,Y+186),'интересные вещи',font=f,fill=(120,124,136))
im.save('/tmp/shot/bg.png')
