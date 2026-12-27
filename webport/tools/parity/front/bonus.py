"""Run update_bonus_race (0x14bb1) on random states in the original machine code, without the car, and
write what each frame does for the test in crates/mm2_core/src/host/bonus.rs (MM2_BONUS_CASES).
Usage: python bonus.py FLAT_BIN SEED COUNT > cases.txt   (needs unicorn; FLAT_BIN is loaded at 0x10000)"""
import random,sys
from unicorn import *; from unicorn.x86_const import *
f=open(sys.argv[1],'rb').read()
u=Uc(UC_ARCH_X86,UC_MODE_32); u.mem_map(0,0x400000); u.mem_write(0x10000,f)
STK=0x3f0000; STOP=0x300000
u.mem_write(STOP,b'\x90\x90')
def w(a,v,n=2): u.mem_write(a,(v&(256**n-1)).to_bytes(n,'little'))
def r(a,n=2,s=False): return int.from_bytes(u.mem_read(a,n),'little',signed=s)
g=lambda q: u.reg_read(q)&0xffff
sg=lambda q: g(q)-((g(q)&0x8000)<<1)
log=[]; sprites=[]
STUBS={0x19954:lambda *_:log.append(1000+(g(UC_X86_REG_EAX)&255)),0x198b2:lambda *_:log.append(2000+g(UC_X86_REG_EAX)),
 0x19ab7:lambda *_:log.append(3000),0x19a43:lambda *_:log.append(4000+(g(UC_X86_REG_EAX)&255)),
 0x19b7d:lambda *_:sprites.extend([sg(UC_X86_REG_EAX),sg(UC_X86_REG_EBX),g(UC_X86_REG_ECX),g(UC_X86_REG_EDX)])}
for a in (0x10e31,0x365f9,0x36a47,0x39d1c,0x157ab,0x320d2,0x1a01e,0x3701a,0x32d9d,0x148f5): STUBS[a]=lambda *_:None
for a,h in STUBS.items():
    if a!=0x19b7d: u.mem_write(a,b'\xc3')
    u.hook_add(UC_HOOK_CODE,h,begin=a,end=a)
random.seed(int(sys.argv[2])); R=random.randrange; C=random.choice
print(*[r(0x7912c+2*i,2,True) for i in range(128)])
V=0x811e3
for k in range(int(sys.argv[3])):
    n=R(4,10); pts=[(R(0x90,1400),R(0x90,1000)) for _ in range(n)]
    nxt=C((0,1,R(1,n),n)); wait=R(1,6) if nxt==0 else 0; hit=C((R(30),29,29,9))
    st=[C((0,0,0x14,0x16,0x18)) for _ in range(n)]
    for i in range(nxt,n): st[i]=0
    if nxt: st[nxt-1]=C((1,5,3,1))
    rnd=[R(256) for _ in range(3)]; cam=(R(0,1200),R(0,800)); mw,mh=C(((1600,1200),(960,1280),(2000,400))); vh=C((224,200,156))
    clk=C(([3,0,0,0,0],[0,0,0,0,R(20)],[R(3),R(10),R(10),R(10),R(60)]))
    vars_=[x for i in range(n) for x in (*pts[i],st[i])]+[-1,0,0]
    frames=60; print(frames,*cam,mw,mh,vh,*rnd,wait,hit,nxt,*clk,*[v&0xffff for v in vars_])
    for i,v in enumerate(vars_): w(V+2*i,v)
    for a,v in ((0x82c51,0),(0x8170d,1),(0x8162d,0),(0x816f5,0),(0x81619,0),(0x8161b,0),(0x816ed,hit),(0x82cc9,320),(0x82ccb,vh),(0x80d99,cam[0]),(0x80d9b,cam[1]),(0x80d6b,mw),(0x80d6f,mh)): w(a,v)
    w(0x816ef,V+6*nxt,4); w(0x816f3,wait); w(0x17efcc,0,4)
    u.mem_write(0x815f1,bytes([0]+clk))
    for a,v in zip((0x806c4,0x806c5,0x806c6),rnd): w(a,v,1)
    frame=R(300,3000); x,y=R(1400),R(1000)
    for q in range(frames):
        frame+=1; at=(r(0x816ef,4)-V)//6-1
        if at>=0 and R(3)==0: x,y=r(V+6*at)-0x74-R(-4,0x24),r(V+6*at+2)-0x74-R(-4,0x24)
        w(0x806a6,frame)
        w(0x80dc5,x); w(0x80dd7,y); w(0x806b6,0x55,1); w(0x80680,0,4); waits=r(0x816f3); log.clear(); sprites.clear()
        w(STK,STOP,4); u.reg_write(UC_X86_REG_ESP,STK); u.reg_write(UC_X86_REG_EAX,0)
        u.emu_start(0x14bb1,STOP,count=200000)
        assert u.reg_read(UC_X86_REG_EIP)==STOP,hex(u.reg_read(UC_X86_REG_EIP))
        print(frame,x,y,waits)
        if g(UC_X86_REG_EAX): print(1); break
        print(0,r(0x816f3),r(0x816ed),(r(0x816ef,4)-V)//6,r(0x8162d),*u.mem_read(0x815f1,6),r(0x806b6,1),*[r(V+6*i+4) for i in range(n+1)],*log,*sprites)
