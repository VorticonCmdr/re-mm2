#!/usr/bin/env python3
"""Unpack the *.SHR archives of the Micro Machines 2 CD: unpack_shr.py ARCHIVE OUTPUT_DIR

Entries start at 38h: name (16 bytes), packed size at +14h, a checksum at +18h that is not checked here
(method unknown), data at +30h in PKWARE "implode" format."""
import os, struct, sys
# PKWARE DCL explode, after the published format (as in zlib's contrib/blast)
def huff(rep):
    L=[]
    for x in rep: L+= [x&15]*((x>>4)+1)
    cnt=[0]*14
    for l in L: cnt[l]+=1
    offs=[0]*15
    for i in range(1,14): offs[i+1 if i<13 else 14]=offs[i]+cnt[i]
    sym=[0]*len(L)
    for s,l in enumerate(L):
        if l: sym[offs[l]]=s; offs[l]+=1
    return cnt,sym
LEN=huff([2,35,36,53,38,23]); DIST=huff([2,20,53,230,247,151,248])
BASE=[3,2,4,5,6,7,8,9,10,12,16,24,40,72,136,264]; EXT=[0,0,0,0,0,0,0,0,1,2,3,4,5,6,7,8]
def explode(d):
    lit,dic=d[0],d[1]; assert lit==0 and 4<=dic<=6,(lit,dic)
    pos=2;buf=0;n=0;out=bytearray()
    def bits(k):
        nonlocal pos,buf,n
        while n<k: buf|=d[pos]<<n; pos+=1; n+=8
        v=buf&((1<<k)-1); buf>>=k; n-=k; return v
    def dec(h):
        cnt,sym=h; code=first=idx=0
        for l in range(1,14):
            code|=bits(1)^1; c=cnt[l]
            if code<first+c: return sym[idx+code-first]
            idx+=c; first=(first+c)<<1; code<<=1
        raise ValueError
    while 1:
        if bits(1):
            s=dec(LEN); ln=BASE[s]+bits(EXT[s])
            if ln==519: return bytes(out),pos
            k=2 if ln==2 else dic
            dist=(dec(DIST)<<k)+bits(k)+1
            for _ in range(ln): out.append(out[-dist])
        else: out.append(bits(8))
if __name__ == '__main__':
    if len(sys.argv) != 3: sys.exit(__doc__)
    d = open(sys.argv[1], 'rb').read(); p = 0x38
    os.makedirs(sys.argv[2], exist_ok=True)
    while p + 0x30 <= len(d):
        name = d[p:p+0x10].split(b'\0')[0].decode('latin1'); size = struct.unpack_from('<I', d, p + 0x14)[0]
        out, used = explode(d[p+0x30:p+0x30+size])
        if not name or '/' in name or '\\' in name or name.startswith('.') or used != size: sys.exit('bad entry at %x' % p)
        with open(os.path.join(sys.argv[2], name), 'xb') as f: f.write(out)
        print(name, len(out)); p += 0x30 + size
