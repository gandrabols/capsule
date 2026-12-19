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
};
Texture2D T0 : register(t0);
Texture2D T1 : register(t1);
SamplerState S : register(s0);
struct V { float4 pos:SV_Position; float2 uv:TEXCOORD0; };
V vs_full(uint i:SV_VertexID){ V o; float2 u=float2((i<<1)&2,i&2); o.uv=u; o.pos=float4(u*float2(2,-2)+float2(-1,1),0,1); return o; }
V vs_quad(uint i:SV_VertexID){ V o; float2 u=float2(i&1,i>>1); float2 px=lerp(quad.xy,quad.zw,u); o.uv=px; o.pos=float4(px/win.xy*float2(2,-2)+float2(-1,1),0,1); return o; }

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
  if(mo.z>0.01){ float an=atan2(u.y*hs.y,u.x*hs.x); d-=mo.z*(0.6*sin(an*5+mo.w*7)+0.4*sin(an*9-mo.w*11)); }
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
    float disp=lens*p.y;
    if(q.w>.5){
      col.r=bg(a-n*disp*.92).r; col.g=bg(a-n*disp).g; col.b=bg(a-n*disp*1.08).b;
    } else col=float3(.16,.17,.2)+.05*(1-a.y/win.y);
    float l=dot(col,float3(.299,.587,.114));
    col=max(lerp(l.xxx,col,lerp(1.45,1.25,p.x)),0);
    float ta=saturate(tint.a+max(l-.18,0)*dens.y*(1-tint.a));
    col=lerp(col,tint.rgb,ta);
    // accent glow from album art
    float2 g=(a-float2(r0.x-r0.z*.55,r0.y+r0.w*.1))/(float2(r0.z*.9,r0.w*1.5));
    col+=accent.rgb*accent.a*exp(-dot(g,g)*2.2);
    // pointer light
    float2 m=(a-p.zw)/(150*s); col+=q.x*.10*exp(-dot(m,m)*2.5);
    // top sheen
    float v=saturate((a.y-(r0.y-r0.w))/(2*r0.w)); col+=.05*pow(1-v,3);
    // rim
    float2 L=normalize(float2(-.55,-.83)); float nl=dot(n,L);
    float spec=pow(saturate(nl),2.5)+.62*pow(saturate(-nl),3.5);
    float rim=smoothstep(1.7*s,.2*s,t);
    col+=rim*(.13+.62*spec);
    col+=exp(-t/(5*s))*(.035+.13*spec);
    col+=(hash(a+win.w)-.5)/255.0*1.5;
    col=saturate(col);
  }
  float body=cov*dens.z;
  float al=body+(1-cov)*sa;
  return float4(col*body,al)*q.z;
}
