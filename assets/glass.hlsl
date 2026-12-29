cbuffer C : register(b0) {
  float4 win;    // W,H px, scale, time
  float4 r0;     // cx,cy,hw,hh px
  float4 r1;     // radius, bubble cx, cy, r
  float4 tint;   // rgb, amount
  float4 accent; // rgb, strength
  float4 p;      // heavy blur mix, refraction px, mouse x,y
  float4 q;      // mouse light, smin k, opacity, has backdrop
  float4 quad;   // x0,y0,x1,y1 px
  float4 dens;   // blur 0..1, dimming over bright content, body opacity, -
  float4 bump[12]; // dock: the glass swells up around big icons (cx, cy, half w, half h)
  float4 nb;     // number of bumps, how softly they melt in
  float4 mo;     // motion: bottom bulge px (+ out, top pinches), side bulge px, ripple px, ripple phase
  float4 mo2;    // a pull toward a point: strength px, x, y; a drop's radius px
  float4 mo3;    // the drop: centre x, y px; how softly it melts in px; -
  float4 lay;    // what lies on the glass comes as a texture: on, a wave is running, -, -
  float4 wv;     // the wave: x of its crest px, strength 0..1, y where it leads px, way it opens (+1 next, -1 back)
  float4 wv2;    // how far it leads px, sway px, phase, half width px
  float4 wv3;    // how much it bends px, shift of the old side px, of the new side px, bottom of the header px
};
cbuffer K : register(b1) {
  float4 pq;     // quad px
  float4 pr;     // cx,cy,hw,hh px
  float4 pk;     // radius, bevel width, bending px, opacity
  float4 pc;     // colour, how much of it
  float4 pl;     // clip px
  float4 pe;     // shadow, rim, +1 raised / -1 carved in, softness of the glare
};
Texture2D T0 : register(t0);
Texture2D T1 : register(t1);
Texture2D T2 : register(t2);
Texture2D T3 : register(t3);
SamplerState S : register(s0);
struct V { float4 pos:SV_Position; float2 uv:TEXCOORD0; };
V vs_full(uint i:SV_VertexID){ V o; float2 u=float2((i<<1)&2,i&2); o.uv=u; o.pos=float4(u*float2(2,-2)+float2(-1,1),0,1); return o; }
V vs_quad(uint i:SV_VertexID){ V o; float2 u=float2(i&1,i>>1); float2 px=lerp(quad.xy,quad.zw,u); o.uv=px; o.pos=float4(px/win.xy*float2(2,-2)+float2(-1,1),0,1); return o; }

V vs_pane(uint i:SV_VertexID){ V o; float2 u=float2(i&1,i>>1); float2 px=lerp(pq.xy,pq.zw,u); o.uv=px; o.pos=float4(px/win.xy*float2(2,-2)+float2(-1,1),0,1); return o; }
float4 ps_copy(V i):SV_Target{ return T2.SampleLevel(S,i.uv,0); }

float4 ps_down(V i):SV_Target{
  float w,h; T0.GetDimensions(w,h); float2 t=1.0/float2(w,h);
  float4 c=T0.Sample(S,i.uv)*4;
  c+=T0.Sample(S,i.uv+t*float2(-1,-1)); c+=T0.Sample(S,i.uv+t*float2(1,-1));
  c+=T0.Sample(S,i.uv+t*float2(-1,1)); c+=T0.Sample(S,i.uv+t*float2(1,1));
  return float4((c/8).rgb,1);
}
float4 ps_up(V i):SV_Target{
  float w,h; T0.GetDimensions(w,h); float2 t=.5/float2(w,h);
  float4 c=T0.Sample(S,i.uv+t*float2(-2,0))+T0.Sample(S,i.uv+t*float2(2,0))+T0.Sample(S,i.uv+t*float2(0,-2))+T0.Sample(S,i.uv+t*float2(0,2));
  c+=2*(T0.Sample(S,i.uv+t*float2(-1,1))+T0.Sample(S,i.uv+t*float2(1,1))+T0.Sample(S,i.uv+t*float2(-1,-1))+T0.Sample(S,i.uv+t*float2(1,-1)));
  return float4((c/12).rgb,1);
}
float box(float2 a){
  float2 d=abs(a-r0.xy)-r0.zw+r1.x; float2 m=max(d,0);
  float n=lerp(2.0,2.5,saturate((r0.w-r1.x)/(r1.x+1)*2));
  float l=pow(pow(m.x+1e-4,n)+pow(m.y+1e-4,n),1.0/n);
  return min(max(d.x,d.y),0)+l-r1.x;
}
float smin(float a,float b,float k){ float h=max(k-abs(a-b),0)/k; return min(a,b)-h*h*k*.25; }
float rbox(float2 a,float4 b){ float rad=min(b.z,b.w)*.62; float2 d=abs(a-b.xy)-b.zw+rad; return length(max(d,0))+min(max(d.x,d.y),0)-rad; }
float sd(float2 a){
  float d=box(a);
  // the glass is a drop of liquid: moving, it bows ahead and pinches behind, and its edge ripples
  float2 hs=max(r0.zw,1); float2 u=(a-r0.xy)/hs;
  d-=mo.x*exp(-u.x*u.x*2.4)*clamp(u.y,-1,1);
  d-=mo.y*exp(-u.y*u.y*2.0)*saturate(abs(u.x));
  if(mo.z>0.01){ float an=atan2(u.y*hs.y,u.x*hs.x); d-=mo.z*sin(an*2+mo.w*3.0); }
  // pulled toward a point (a file held near, the pointer close by)
  if(mo2.x>0.01){ float2 g=(a-mo2.yz)/(80*win.z); d-=mo2.x*exp(-dot(g,g)); }
  // a second drop that pours out of the glass or is drawn back in
  if(mo2.w>0.5){ float b=length(a-mo3.xy)-mo2.w; float k=max(mo3.z,0.01); float h=max(k-abs(d-b),0)/k; d=min(d,b)-h*h*k*.25; }
  // the dock rises in one smooth hill under the pointer (bump[0]: centre x, top y, height, width; bump[1]: x span, softness)
  if(nb.x>0.5){
    float4 e=bump[0]; float4 sp=bump[1];
    float t=(a.x-e.x)/e.w; float g=exp(-t*t*.5);
    float hh=e.z*g; float dh=-hh*t/e.w;
    float f=((e.y-hh)-a.y)/sqrt(1+dh*dh);
    f=max(f,max(sp.x-a.x,a.x-sp.y));
    f=max(f,a.y-(r0.y+r0.w));
    d=smin(d,f,sp.z);
  }
  // the edge leans a little toward the pointer, like a drop
  float2 mp=(a-p.zw)/(70*win.z);
  d-=q.x*2.6*win.z*exp(-dot(mp,mp));
  if(r1.w>0.5){
    float b=length(a-r1.yz)-r1.w; float k=max(q.y,0.01);
    float h=max(k-abs(d-b),0)/k; d=min(d,b)-h*h*k*.25;
  }
  return d;
}
float3 bg(float2 px){
  float2 u=px/win.xy;
  return lerp(T0.Sample(S,u).rgb,T1.Sample(S,u).rgb,dens.x);
}
float hash(float2 a){ return frac(sin(dot(a,float2(12.9898,78.233)))*43758.5453); }

// ---- the body of the glass at a point: what is behind it, bent by `o`, coloured, without its rim ----
float3 inside(float2 a,float2 o){
  float s=win.z; float3 col;
  if(q.w>.5){
    col.r=bg(a-o*.92).r; col.g=bg(a-o).g; col.b=bg(a-o*1.08).b;
  } else col=float3(.16,.17,.2)+.05*(1-a.y/win.y);
  float l=dot(col,float3(.299,.587,.114));
  col=max(lerp(l.xxx,col,lerp(1.45,1.38,p.x)),0);
  float ta=saturate(tint.a+max(l-.18,0)*dens.y*(1-tint.a));
  col=lerp(col,tint.rgb,ta);
  // accent glow from album art
  float2 g=(a-float2(r0.x-r0.z*.55,r0.y+r0.w*.1))/(float2(r0.z*.9,r0.w*1.5));
  col+=accent.rgb*accent.a*exp(-dot(g,g)*2.2);
  // pointer light
  float2 m=(a-p.zw)/(150*s); col+=q.x*.10*exp(-dot(m,m)*2.5);
  // top sheen
  float v=saturate((a.y-(r0.y-r0.w))/(2*r0.w)); col+=.05*pow(1-v,3);
  return col;
}
// a texture that lies on the glass, over `base`, its colours split a little where the glass bends them
float3 over(float3 base,Texture2D T,float2 a,float2 o,float k){
  float4 g=T.SampleLevel(S,(a+o)/win.xy,0);
  if(dot(o,o)<.01||k<.001) return base*(1-g.a)+g.rgb;
  float4 r=T.SampleLevel(S,(a+o*(1-k))/win.xy,0); float4 b=T.SampleLevel(S,(a+o*(1+k))/win.xy,0);
  return base*(1-float3(r.a,g.a,b.a))+float3(r.r,g.g,b.b);
}

// ---- the wave that carries one tab away and brings the next: a ridge of liquid glass, seen as a height map ----
float crest(float y){ float u=(y-wv.z)/(.8*r0.w+1); return wv.x-wv.w*(wv2.x/(1+u*u)+wv2.y*sin(y/(58*win.z)+wv2.z)); }
float side(float2 a){ return (a.x-crest(a.y))*wv.w; }      // > 0: already the new tab
float height(float2 a){
  float k=side(a)/wv2.w; float c=saturate(1-k*k); float h=c*c;
  // small ripples run ahead of it
  float f=k+1.75; return h+.022*sin(k*6.4+wv2.z)*exp(-f*f*2.0);
}
float2 slope(float2 a){ float e=1.5*win.z; return float2(height(a+float2(e,0))-height(a-float2(e,0)),height(a+float2(0,e))-height(a-float2(0,e)))/(2*e)*wv2.w; }

float4 ps_glass(V i):SV_Target{
  float2 a=i.uv; float s=win.z;
  float d=sd(a);
  float cov=saturate(.5-d);
  // two-layer shadow
  float sh1=sd(a-float2(0,10*s)); float sh2=sd(a-float2(0,2*s));
  float big=lerp(14,34,p.x)*s;
  float sa=.34*pow(saturate(1-(sh1+big*.35)/(big*1.35)),2.2)+.20*pow(saturate(1-sh2/(7*s)),2);
  sa=saturate(sa);
  float3 col=0;
  if(cov>0){
    float e=1.0*s;
    float2 n=float2(sd(a+float2(e,0))-sd(a-float2(e,0)), sd(a+float2(0,e))-sd(a-float2(0,e)));
    n/=max(length(n),1e-4);
    float t=max(-d,0);
    float edge=min(r0.w*.95,lerp(15,24,p.x)*s);
    float x=saturate(1-t/edge);
    float lens=1-sqrt(max(1-x*x,0));            // circular bevel
    float2 bend=n*lens*p.y;
    float2 g=0; float on=lay.y*wv.y;
    if(on>.001){ g=slope(a); bend-=g*wv3.x*on*1.8; }
    col=inside(a,bend);
    // rim
    float2 L=normalize(float2(-.55,-.83)); float nl=dot(n,L);
    float spec=pow(saturate(nl),2.5)+.62*pow(saturate(-nl),3.5);
    float rim=smoothstep(1.7*s,.2*s,t);
    float2 mp=(a-p.zw)/(120*s); float near=q.x*exp(-dot(mp,mp));   // the edge lights up by the pointer
    col+=rim*(.13+.62*spec+.45*near);
    col+=exp(-t/(5*s))*(.035+.13*spec+.05*near);
    if(lay.x>.5){
      if(on>.001){
        float w=side(a); float2 o=g*wv3.x*on;
        float hd=1-smoothstep(wv3.w-6*s,wv3.w,a.y); // the header is the same on both sides
        float m=max(hd,smoothstep(-.8*s,.8*s,w)); float body=1-hd; o*=1-.45*hd;
        float3 A=col,B=col;
        if(m<1) A=over(col,T3,a+float2(wv3.y*wv.w*body,0),o,.07);
        if(m>0) B=over(col,T2,a-float2(wv3.z*wv.w*body,0),o,.07);
        col=lerp(A,B,m);
        // light on the ridge: a surface normal from its slope, two lamps, and the colours around it at grazing angles
        float3 N=normalize(float3(-g*1.05,1));
        float s1=pow(saturate(dot(N,normalize(float3(-.55,-.28,.79)))),110);
        float s2=pow(saturate(dot(N,normalize(float3(.62,.20,.76)))),80);
        float fr=pow(1-N.z,1.6);
        float3 env=T1.SampleLevel(S,(a+g*60*s)/win.xy,0).rgb;
        float hh=height(a);
        col*=1-.30*on*fr;
        col+=on*(.72*s1+.42*s2+.62*fr*(env*.9+.10)+.035*hh);
      } else col=over(col,T2,a,0,0);
    }
    col+=(hash(a+win.w)-.5)/255.0*1.5;
    col=saturate(col);
  }
  float body=cov*dens.z;
  float al=body+(1-cov)*sa;
  return float4(col*body,al)*q.z;
}
// the two sides of a running wave as one flat layer: a new wave can start from it
float4 ps_mix(V i):SV_Target{
  float2 a=i.uv*win.xy; float hd=1-smoothstep(wv3.w-6*win.z,wv3.w,a.y); float body=1-hd;
  float m=max(hd,smoothstep(-.8*win.z,.8*win.z,side(a)));
  return lerp(T3.SampleLevel(S,(a+float2(wv3.y*wv.w*body,0))/win.xy,0),T2.SampleLevel(S,(a-float2(wv3.z*wv.w*body,0))/win.xy,0),m);
}

// ---- panes: cards, buttons and fields cut from their own piece of glass ----
float pbox(float2 a){
  float2 d=abs(a-pr.xy)-pr.zw+pk.x; float2 m=max(d,0);
  float n=lerp(2.0,2.5,saturate((min(pr.z,pr.w)-pk.x)/(pk.x+1)*2));
  float l=pow(pow(m.x+1e-4,n)+pow(m.y+1e-4,n),1.0/n);
  return min(max(d.x,d.y),0)+l-pk.x;
}
float2 pnorm(float2 a){ float e=.75*win.z; float2 n=float2(pbox(a+float2(e,0))-pbox(a-float2(e,0)),pbox(a+float2(0,e))-pbox(a-float2(0,e))); return n/max(length(n),1e-4); }
float pclip(float2 a){ float4 k=saturate(float4(a-pl.xy,pl.zw-a)+.5); return k.x*k.y*k.z*k.w; }
float pshade(float2 a,float r){ float d=pbox(a-float2(0,r*.34)); return pe.x*pow(saturate(1-(d+r*.3)/(r*1.3)),2.2); }

float4 ps_pane(V i):SV_Target{
  float2 a=i.uv; float s=win.z;
  float cl=pclip(a); if(cl<=0) discard;
  float d=pbox(a); float cov=saturate(.5-d);
  float sa=pshade(a,13*s)*(1-cov);
  float3 C=0; float A=0;
  if(cov>0){
    float2 n=pnorm(a); float t=max(-d,0);
    float v=saturate((a.y-(pr.y-pr.w))/(2*pr.w));
    float up=pe.z;                                  // raised glass is lit from above, a carved field from below
    float f=saturate(pc.a*(up>0?1.28-.56*v:.86+.28*v)); C=pc.rgb*f; A=f;
    // the bevel bends what is behind and lets its colour through
    float x=saturate(1-t/pk.y); float lens=1-sqrt(max(1-x*x,0)); float2 o=n*lens*pk.z*up;
    float3 b=float3(.30,.31,.36);
    if(q.w>.5) b=lerp(float3(T1.SampleLevel(S,(a-o*.85)/win.xy,0).r,T1.SampleLevel(S,(a-o)/win.xy,0).g,T1.SampleLevel(S,(a-o*1.15)/win.xy,0).b),T0.SampleLevel(S,(a-o)/win.xy,0).rgb,.22);
    float l=dot(b,float3(.299,.587,.114)); b=max(lerp(l.xxx,b,1.6),0);
    b=lerp(b,tint.rgb,saturate(.30+max(l-.35,0)*.7));
    b=lerp(b,pc.rgb*(.62+.5*l),saturate(pc.a*1.1));
    float e=x*x*(up>0?.62:.34)*pe.y;
    C=C*(1-e)+b*e; A=A*(1-e)+e;
    // light: a thin bright line where the edge faces the lamp, a softer one opposite
    float2 L=normalize(float2(-.48,-.88))*up; float nl=dot(n,L);
    float spec=pow(saturate(nl),2.2)+.45*pow(saturate(-nl),3);
    float2 mp=(a-p.zw)/(105*s); float near=q.x*exp(-dot(mp,mp));
    float ln=smoothstep(1.5*s,.25*s,t);
    C+=pe.y*(ln*(.055+.40*spec+.42*near)+exp(-t/(3.6*s))*(.012+.085*spec+.05*near));
    // glare: a soft band from the top left, as if from a window
    float gl=saturate(1-((a.x-(pr.x-pr.z))/(2*pr.z)*.62+v*1.05)); C+=pe.w*gl*gl*(up>0?1:0);
    // the pointer carries a light with it
    float2 mq=(a-p.zw)/(170*s); C+=pe.w*1.1*q.x*exp(-dot(mq,mq)*2.2);
  }
  return float4(C*cov,A*cov+sa)*cl*pk.w;
}
// a drop of clear glass lying on top of everything: it bends the letters and icons under it
float4 ps_lens(V i):SV_Target{
  float2 a=i.uv; float s=win.z;
  float cl=pclip(a); if(cl<=0) discard;
  float d=pbox(a); float cov=saturate(.5-d);
  float sa=pshade(a,15*s)*(1-cov);
  float3 C=0;
  if(cov>0){
    float2 n=pnorm(a); float t=max(-d,0);
    float v=saturate((a.y-(pr.y-pr.w))/(2*pr.w));
    float x=saturate(1-t/pk.y); float lens=1-sqrt(max(1-x*x,0)); float2 o=-n*lens*pk.z;
    C=inside(a,-o*1.6);
    C=over(C,T2,a,o,.14);
    C=lerp(C,pc.rgb,saturate(pc.a*(1.25-.5*v)));
    float2 L=normalize(float2(-.48,-.88)); float nl=dot(n,L);
    float spec=pow(saturate(nl),2.0)+.7*pow(saturate(-nl),2.6);
    float2 mp=(a-p.zw)/(105*s); float near=q.x*exp(-dot(mp,mp));
    float ln=smoothstep(1.6*s,.25*s,t);
    C+=pe.y*(ln*(.10+.62*spec+.35*near)+exp(-t/(4.2*s))*(.02+.15*spec));
    C+=pe.w*pow(1-v,2.5);
  }
  return float4(saturate(C)*cov,cov+sa)*cl*pk.w;
}

// ---- the timer: a ball of glass with liquid in it, seen a little from above ----
// pk: the inside against the outside, level -1..1, phase of the ripples, opacity;  pc: the liquid;  pe: how it leans, ripples, pointer over it, glow
float ripple(float2 u,float f){ return .58*sin(3.3*u.x-f)+.30*sin(2.1*u.x+3.7*u.y+f*1.21)+.12*sin(5.9*u.y-f*1.7); }
float4 ps_ball(V i):SV_Target{
  float2 a=i.uv; float cl=pclip(a); if(cl<=0) discard;
  float R=pr.z; float s=win.z*clamp(R/(win.z*48),.55,1);   // a small ball has a thinner wall and a smaller shadow
  float2 q=(a-pr.xy)/R; float l=length(q); float t=(1-l)*R; float cov=saturate(t+.5);
  float full=saturate(pk.y*.5+.5);
  float3 lq=pc.rgb; float3 deep=lq*float3(.80,.48,.5), mid=lq*float3(.96,.80,1), hot=lerp(lq,saturate(lq*.5+float3(.50,.62,.60)),.45);
  // under it: its shadow, and the light that went through the liquid
  float ds=(length(a-pr.xy-float2(0,6*s))-R)/(18*s); float sa=.30*pow(saturate(1-ds),2.4)*(1-cov);
  float2 gq=(q-float2(.10,1.0))/float2(.62,.20); float3 glow=lq*(.26*full*pe.w*exp(-dot(gq,gq)*1.6))*(1-cov);
  float3 C=0;
  if(cov>0){
    float2 nq=q/max(l,1e-4); float z0=sqrt(saturate(1-l*l));
    float2 L=normalize(float2(-.48,-.88)); float nl=dot(nq,L);
    // the shell bends what is behind it
    float x=saturate(1-t/(17*s)); float lens=1-sqrt(max(1-x*x,0));
    C=inside(a,nq*lens*24*s);
    C*=1-.20*z0; C+=.030*pow(1-z0,1.5);
    // ---- the liquid: where the line of sight meets its surface
    float2 u=q/pk.x; float ll=dot(u,u); float z=sqrt(saturate(1-ll)); float within=saturate((pk.x-l)*R+.5);
    float sn=.293, cs=.956; float3 n=normalize(float3(pe.x,cs,sn)); float3 D=float3(0,-sn,cs);
    float base=pk.y-u.x*n.x+u.y*n.y; float zs=base/n.z; float2 w=0; float3 P=0;
    [unroll] for(int k=0;k<2;k++){ P=float3(u.x,-u.y,clamp(zs,-z,z)); w=float2(P.x,dot(P,D)); zs=(base+pe.y*ripple(w,pk.z))/n.z; }
    P=float3(u.x,-u.y,clamp(zs,-z,z)); w=float2(P.x,dot(P,D));
    float e=.02; float2 gr=float2(ripple(w+float2(e,0),pk.z)-ripple(w-float2(e,0),pk.z),ripple(w+float2(0,e),pk.z)-ripple(w-float2(0,e),pk.z))*pe.y/(2*e);
    float3 ns=normalize(n-gr.x*float3(1,0,0)-gr.y*D);
    float f1=z-zs, f2=zs+z; float w1=max(fwidth(f1),1e-3), w2=max(fwidth(f2),1e-3), w0=max(fwidth(zs),1e-3);
    float top=saturate(f1/w1+.5), wet=saturate(f2/w2+.5)*within, sub=saturate(zs/w0+.5);
    // its body: thin at the rim and bright, deep in the middle; the light from the lamp gathers on the far side
    float path=max(min(z,zs)+z,0)*.5; float opp=dot(u,-L);
    float3 B=lerp(mid,deep,smoothstep(.10,.85,path));
    float ca=pow(saturate(opp*.55+.45),3)*smoothstep(.30,1,sqrt(ll)); B=lerp(B,hot,saturate(ca*.66));
    B+=lq*.16*exp(-max(-(f1)/w1,0)/(5*s))*(1-top);                       // a bright skin right under the surface
    // its surface: a mirror for the lamp, darker at the back
    float3 S1=lerp(deep*.86,mid,saturate(w.y*.55+.42));
    float3 rf=float3(2*ns.z*ns.x,2*ns.z*ns.y,2*ns.z*ns.z-1); float3 lp=normalize(float3(-1.1,1.5,-1.9)-P);
    float gl=pow(saturate(dot(rf,lp)),26); S1+=lerp(lq,1,.62)*(.42*gl*saturate(R/(win.z*60)));
    float3 W=lerp(B,S1,top);
    // the lines where it meets the glass
    float3 cream=lerp(lq,float3(1,1,.88),.71);
    W=lerp(W,cream,saturate((.62+.30*pe.z)*exp(-abs(f1)/w1/(.8*s))+(.26+.20*pe.z)*exp(-abs(f2)/w2/(.7*s))));
    C+=lq*.10*exp(-max(-f2/w2,0)/(16*s))*(1-wet)*within*step(-.999,pk.y);   // warm light on the empty glass above it
    C=lerp(C,W*lerp(.92,1,pe.w),wet*pc.a);
    // ---- what stands in the middle of the ball: under the surface it is bent and takes some of the colour
    float2 o=(-(a-pr.xy)*.035+float2(n.x*14,0)*s)*sub*within;
    // a soft shade around the figures keeps them clear of the bright parts of the liquid
    float sh=0; [unroll] for(int j=0;j<8;j++){ float g=j*.7853982; sh+=T2.SampleLevel(S,(a+o+float2(cos(g)*3.2,sin(g)*3.2-1.0)*s)/win.xy,0).a; }
    C*=1-.40*saturate(sh/8-.12)*within;
    C=over(C,T2,a,o,.10);
    float ahead=max(min(z,zs),0); C=lerp(C,W,saturate(1-exp(-1.2*ahead))*.10*sub*wet);
    // ---- the front of the glass
    float spec=pow(saturate(nl),2.2)+.62*pow(saturate(-nl),2.8);
    float2 mp=(a-p.zw)/(105*s); float near=q.x*exp(-dot(mp,mp));
    float ln=smoothstep(1.6*s,.25*s,t);
    C+=.7*(ln*(.12+.62*spec+.35*near)+exp(-t/(4.6*s))*(.03+.16*spec));
    C+=(.05+.10*spec)*exp(-abs(l-pk.x)*R/(.8*s));                          // the inner wall
    float ang=acos(clamp(nl,-1,1)); float arc=smoothstep(.66,.20,ang)*smoothstep(.80,.845,l)*(1-smoothstep(.875,.915,l)); C+=.26*arc;
    float an2=acos(clamp(-nl,-1,1)); C+=.12*smoothstep(.42,.10,an2)*smoothstep(.84,.87,l)*(1-smoothstep(.885,.915,l));
    float2 gg=(q-float2(-.22,-.62))/float2(.66,.30); C+=.075*pow(saturate(1-dot(gg,gg)),1.4);
  }
  return float4((saturate(C)*cov+glow),cov+sa)*cl*pk.w;
}
