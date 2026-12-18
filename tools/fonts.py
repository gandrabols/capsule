from fontTools import subset
from fontTools.ttLib import TTFont
S='/usr/share/fonts/opentype/inter/'
for src,name in(('Inter-Regular','OsR'),('Inter-Medium','OsM'),('Inter-SemiBold','OsS'),('InterDisplay-SemiBold','OsD')):
    f=TTFont(S+src+'.otf'); cm=f.getBestCmap()
    # tabular digits by default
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
    o=subset.Options(); o.layout_features=['kern','mark','mkmk','ccmp','locl']; o.name_IDs=['*']; o.hinting=False; o.desubroutinize=False
    s=subset.Subsetter(o); u=list(range(0x20,0x250))+list(range(0x400,0x530))+list(range(0x2010,0x2030))+[0x2030,0x2032,0x2033,0x20ac,0x2116,0x2122,0x2190,0x2191,0x2192,0x2193,0x2212,0x221e,0x2022,0x2026,0x2318]
    s.populate(unicodes=u); s.subset(f)
    n=f['name']; n.names=[r for r in n.names if r.nameID in(0,13,14)]
    for i,v in((1,name),(2,'Regular'),(3,name),(4,name),(6,name)): n.setName(v,i,3,1,0x409); n.setName(v,i,1,0,0)
    f['OS/2'].usWeightClass=400; f['OS/2'].fsSelection=0x40; f['head'].macStyle=0
    if 'STAT' in f: del f['STAT']
    f.save(f'assets/{name}.otf')
