"""Run check_course_route (0x2d704) of the original on changed and random courses and compare the
message, the length, and where the map editor opens, with examples/road_check.rs.
Usage: python road.py FLAT_BIN ROAD_CHECK SEED COUNT COURSE...   (needs unicorn; FLAT_BIN is loaded at 0x10000)"""
import random,subprocess,sys
from collections import Counter
from unicorn import *; from unicorn.x86_const import *
flat=open(sys.argv[1],'rb').read(); random.seed(int(sys.argv[3])); R=random.randrange
heads=[open(f,'rb').read(0x400) for f in sys.argv[5:]]
u=Uc(UC_ARCH_X86,UC_MODE_32); u.mem_map(0,0x800000); u.mem_write(0x10000,flat); STOP,STK=0x700000,0x7f0000
def w(a,v,n=2): u.mem_write(a,(v&(256**n-1)).to_bytes(n,'little'))
def r(a,n=2): return int.from_bytes(u.mem_read(a,n),'little')
shown=[]
u.mem_write(0x2da99,b'\xc3'); u.mem_write(0x2d619,b'\xc3')
def show(uc,*_):
    shown.append(uc.reg_read(UC_X86_REG_EAX)&0xffff)
    if shown[-1]==3: uc.emu_stop()
u.hook_add(UC_HOOK_CODE,show,begin=0x2da99,end=0x2da99)
cases=[]
for k in range(int(sys.argv[4])):
    h=bytearray(random.choice(heads)); g=0x1b
    kind=R(4)
    if kind==0:
        for _ in range(1+R(3)): h[g+R(625)]=R(30)
    elif kind==1:                       # shift, so that roads touch the edges
        s=(R(25)*25+R(25)); q=h[g:g+625]; h[g:g+625]=q[s:]+q[:s]
    elif kind==2:                       # change squares of the road
        road=[i for i in range(625) if h[g+i] in (0,1,2,3,4,6,7,*range(0x13,0x19))]
        for _ in range(1+R(4)): h[g+random.choice(road)]=random.choice((0,1,2,3,4,5,6,7,8,0x13,0x16))
    else:
        for i in range(625): h[g+i]=random.choice((1,2,3,4,3,4,6,7))
        h[g+R(625)]=0
    cases.append(bytes(h))
def comb(n,bottom,tooth):
    """A closed road over n columns (even), with teeth to line `tooth` and the way back in line `bottom`."""
    way=[(1,y) for y in range(bottom-1,0,-1)]
    for c in range(2,n+1): way+=[(c,y) for y in (range(1,tooth+1) if c%2==0 else range(tooth,0,-1))]
    way+=[(n,y) for y in range(tooth+1,bottom+1)]+[(c,bottom) for c in range(n-1,0,-1)]
    h=bytearray(heads[0]); h[0x1b:0x1b+625]=bytes([5])*625
    for i,(x,y) in enumerate(way):
        a,b=way[i-1],way[(i+1)%len(way)]; d1,d2=(x-a[0],y-a[1]),(b[0]-x,b[1]-y)
        h[0x1b+x*25+y]=(1 if d1[0]==0 else 2) if d1==d2 else 3 if d2==(-d1[1],-d1[0]) else 4
    x,y=way[1]; h[0x1b+x*25+y]=0
    return bytes(h)
cases+=[comb(n,b,t) for n in range(2,24,2) for b in range(4,24) for t in range(2,b)]
got=subprocess.run([sys.argv[2]],input='\n'.join(c.hex() for c in cases),capture_output=True,text=True); print(got.stderr[-500:])
got=[tuple(map(int,l.split())) for l in got.stdout.split('\n') if l]
bad=hang=0; seen=Counter()
s16=lambda v:v-65536 if v>32767 else v
for c,g in zip(cases,got,strict=True):
    u.mem_write(0xb0354,c); shown.clear()
    w(STK,STOP,4); u.reg_write(UC_X86_REG_ESP,STK); u.reg_write(UC_X86_REG_EAX,1)
    u.emu_start(0x2d704,STOP,count=300000)
    if not shown: hang+=1; bad+=g[0]!=2; continue
    m=shown[0]; seen[m]+=1
    want=(0,) if m==0 else (3,r(0x82cd9)) if m==3 else (m,r(0x82cd9),r(0x82cd7),*(s16(r(a)) for a in (0x80dc5,0x80dd7,0x80d99,0x80d9b)))
    if want!=g:
        bad+=1
        if bad<8: print(want,g)
print('roads',len(cases),'different',bad,'original never ends',hang,'messages',dict(seen))
