# Fonts of the themes: static cuts of variable Google Fonts (all SIL OFL 1.1), Latin and Cyrillic only.
# Usage: python3 tools/theme_fonts.py <folder with the variable .ttf files>
import sys
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools.ttLib.removeOverlaps import removeOverlaps
D=sys.argv[1]+'/'
# a cut whose key ends with * keeps its own digit widths (big clocks); the others get digits of one width
CUTS=[('InterTight','It',{'L*':300,'R':400,'M':500,'S':600,'B':700,'X*':800}),('JetBrainsMono','Jb',{'R':400,'M':500,'S':700,'X':800}),
('Onest','On',{'L*':300,'R':400,'M':500,'S':600}),('Golos','Go',{'R':400,'M':500,'S':600}),
('Jost','Jo',{'L*':300,'R':400,'M':500,'S':600}),('Handjet','Hj',{'R*':400,'M*':500})]
# fonts without Cyrillic borrow it: (from, how much to scale)
BORROW={}
CYR=list(range(0x400,0x460))+[0x490,0x491,0x2116]
U=list(range(0x20,0x250))+list(range(0x400,0x460))+[0x490,0x491]+list(range(0x2010,0x2030))+[0x2030,0x2032,0x2033,0x20ac,0x2116,0x2122,0x2190,0x2191,0x2192,0x2193,0x2212,0x221e,0x2022,0x2026,0xd7,0xf7,0x221a,0x202f]
tot=0
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.recordingPen import DecomposingRecordingPen
def lend(f,g,codes,scale=1.):
    # signs a font does not have come from another one, drawn to the same size
    have=f.getBestCmap(); src=g.getBestCmap(); k=scale*f['head'].unitsPerEm/g['head'].unitsPerEm; gs=g.getGlyphSet()
    for c in codes:
        if c in have or (c!=0x202f and c not in src): continue
        n='lent%04X'%c; p=TTGlyphPen(None)
        if c==0x202f: w=int(f['hmtx'][have[0x20]][0]*0.7)
        else:
            q=DecomposingRecordingPen(gs); gs[src[c]].draw(q); q.replay(TransformPen(p,(k,0,0,k,0,0))); w=int(g['hmtx'][src[c]][0]*k)
        f.setGlyphOrder(f.getGlyphOrder()+[n]); gl=p.glyph(); f['glyf'].glyphs[n]=gl; f['hmtx'].metrics[n]=(w,0)
        gl.recalcBounds(f['glyf']); f['hmtx'].metrics[n]=(w,getattr(gl,'xMin',0) or 0)
        for t in f['cmap'].tables:
            if t.isUnicode(): t.cmap[c]=n
for src,short,cuts in CUTS:
    for k,w in cuts.items():
        own=k.endswith('*'); k=k.rstrip('*')
        f=TTFont(D+src+'.ttf'); ax={a.axisTag:a.defaultValue for a in f['fvar'].axes}; ax['wght']=w
        if 'opsz' in ax: ax['opsz']=min(f['fvar'].axes[[a.axisTag for a in f['fvar'].axes].index('opsz')].maxValue,60)
        f=instancer.instantiateVariableFont(f,ax)
        if 'GSUB' in f and not own:
            gs=f['GSUB'].table; mp={}
            for fr in gs.FeatureList.FeatureRecord:
                if fr.FeatureTag=='tnum':
                    for li in fr.Feature.LookupListIndex:
                        for st in gs.LookupList.Lookup[li].SubTable:
                            st=getattr(st,'ExtSubTable',st)
                            if hasattr(st,'mapping'): mp.update(st.mapping)
            for t in f['cmap'].tables:
                for c in range(0x30,0x3a):
                    if c in t.cmap and t.cmap[c] in mp: t.cmap[c]=mp[t.cmap[c]]
        if src in BORROW:
            g=TTFont(D+BORROW[src][0]+'.ttf'); lend(f,instancer.instantiateVariableFont(g,{'wght':max(min(w,g['fvar'].axes[0].maxValue),400)}),CYR,BORROW[src][1])
        if src!='Golos': lend(f,instancer.instantiateVariableFont(TTFont(D+'Golos.ttf'),{'wght':min(max(w,400),600)}),[0x2190,0x2191,0x2192,0x2193,0x2212,0xd7,0xf7,0x202f])
        o=subset.Options(); o.layout_features=['kern','mark','mkmk','ccmp']; o.name_IDs=['*']; o.hinting=False
        s=subset.Subsetter(o); s.populate(unicodes=U); s.subset(f)
        # letters built of overlapping pieces are melted into one outline: big ones draw faster and cleaner
        removeOverlaps(f, removeHinting=True, ignoreErrors=True)
        name=short+k; n=f['name']; n.names=[r for r in n.names if r.nameID in(0,13,14)]
        for i,v in((1,name),(2,'Regular'),(3,name),(4,name),(6,name)): n.setName(v,i,3,1,0x409)
        f['OS/2'].usWeightClass=400; f['OS/2'].fsSelection=0x40; f['head'].macStyle=0
        for t in('STAT','DSIG','meta'):
            if t in f: del f[t]
        p=f'assets/themes/{name}.ttf'; f.save(p); import os; tot+=os.path.getsize(p); print(name,os.path.getsize(p),0x430 in f.getBestCmap(), end='; ')
print('\ntotal',tot)
