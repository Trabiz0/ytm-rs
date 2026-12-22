import sys,zipfile,plistlib
src,dst=sys.argv[1:3]; OFF=0xb07bd4
RET=bytes.fromhex('c0035fd6')
z=zipfile.ZipFile(src)
with zipfile.ZipFile(dst,'w',zipfile.ZIP_DEFLATED,compresslevel=9) as o:
    for i in z.infolist():
        d=z.read(i)
        if i.filename=='Payload/Aeri.app/ytm-rs':
            # stp x24,x23,[sp,#-0x40]! ; stp x22,x21,[sp,#0x10]
            assert d[OFF:OFF+8]==bytes.fromhex('f85fbca9f65701a9'),d[OFF:OFF+8].hex()
            d=d[:OFF]+RET+d[OFF+4:]
        elif i.filename=='Payload/Aeri.app/Info.plist':
            p=plistlib.loads(d);p['CFBundleShortVersionString']='0.5.0.31';p['CFBundleVersion']='31'
            d=plistlib.dumps(p,fmt=plistlib.FMT_BINARY)
        o.writestr(i,d)
a,b=zipfile.ZipFile(src),zipfile.ZipFile(dst)
assert a.namelist()==b.namelist() and b.testzip() is None
for n in a.namelist():
    x,y=a.read(n),b.read(n)
    assert a.getinfo(n).external_attr==b.getinfo(n).external_attr
    if x!=y: print('changed',n,len(x),len(y),[hex(k) for k in range(len(x)) if x[k]!=y[k]] if len(x)==len(y) and n.endswith('ytm-rs') else '')
