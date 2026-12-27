"""Run update_race (0x13ff2) up to the end of its lap and finish block (0x14394) on random states,
in the original machine code, and compare with crates/mm2_core/examples/finish_check.rs.
Usage: python emu.py FLAT_BIN FINISH_CHECK SEED COUNT   (needs unicorn; FLAT_BIN is loaded at 0x10000)"""
import random,subprocess,sys
from unicorn import *; from unicorn.x86_const import *
f=open(sys.argv[1],'rb').read()
u=Uc(UC_ARCH_X86,UC_MODE_32); u.mem_map(0,0x400000); u.mem_write(0x10000,f)
STK=0x3f0000; STOP=0x300000
u.mem_write(STOP,b'\x90\x90')
log=[]
def w(a,v,n=2): u.mem_write(a,(v&(256**n-1)).to_bytes(n,'little'))
def r(a,n=2): return int.from_bytes(u.mem_read(a,n),'little')
eax=lambda: u.reg_read(UC_X86_REG_EAX)
def speech(*_):
    if r(0x82cfb)==0: w(0x82cfb,0x78); log.append(2000+(eax()&0xffff))
STUBS={0x19954:lambda *_:log.append(1000+(eax()&255)),0x198b2:speech,0x19ab7:lambda *_:log.append(3000),0x19a43:lambda *_:log.append(4000+(eax()&255))}
for a in (0x10e31,0x19b49,0x19b7d,0x33a8a,0x365f9,0x36a47,0x37d6b,0x39c50,0x39d1c,0x35c26,0x35bc0,0x3854c): STUBS[a]=lambda *_:None
for a,h in STUBS.items(): u.mem_write(a,b'\xc3'); u.hook_add(UC_HOOK_CODE,h,begin=a,end=a)
random.seed(int(sys.argv[3])); R=random.randrange; C=random.choice
RND=(0x806c4,0x806c5,0x806c6)
digits=lambda: [R(6),R(6),R(10),R(10),R(10),R(60)]
cases=[];want=[];seen={}
def clock():
    k=R(6)
    if k==0: return [C((4,R(4))),5,9,9,9,59]
    if k==1: return [0,C((1,2)),R(10),R(10),R(10),C((58,59,R(60)))]
    return [R(5)]+digits()[1:]
table=list(f[0x7d1c0-0x10000:0x7d1c0-0x10000+55])
for k in range(int(sys.argv[4])):
    pl=C((1,1,1,1,2,3,4)); tt=int(pl==1 and R(4)==0); vs=int(pl==1 and R(6)==0); tr=C((0x10,5,R(60))); fr=C((5,13,R(65536))); cd=C((0,0,0,1,40)); skip=R(4)==0
    rnd=[R(256) for _ in range(3)]; dl=C((0,0,1,77))
    cars=[[C((0,1,5,6,7,8,0x1f,0x20,0x3f,0x40,0x5f,0x60,0x7f,0x80,0xa7,0xa8,0x57,R(180)))+256*R(8),C((0,1,2,3,3,R(7)))]+C(([1]*4,[1]*4,[R(2) for _ in range(4)])) for _ in range(4)]
    clk=clock(); shown=digits(); sf=C((0,0,1,0x96)); best=C((digits(),[9,5,9,9,9,0])); last=C((digits(),[0]*6,clk)); cw=C((0,0,1,2))
    if last>clk: last=[0]*6
    pla=random.sample((0,2,4,6),4) if R(5) else [C((0,2,4,6)) for _ in range(4)]
    n=R(5); order=random.sample((1,2,3,4),n)+[0]*(4-n)
    if R(8)==0: order=[C((0,1,2,3,4)) for _ in range(4)]
    tm=C((0,0,0,1,0x1e,0x1f,0x31,0x32,0x33,0x4b,0x4c,0xf8,0xf9,0x15d,R(0x160))); ew=C((0,0,0,1,R(200))); we=int(ew>0 and R(3)>0); br=R(2)
    al=R(2); lv=C((*range(10),10,11)); wt=R(2)
    tab=table[:]
    if al and lv<10 and R(3)==0: tab[lv*5:lv*5+5]=clk[:5]; 
    if R(12)==0 and lv<10: tab[lv*5:lv*5+10]=clk+shown[:4]
    row=[pl,tt,vs,tr,fr,int(cd!=0),int(skip),*rnd,dl]
    for c in cars: row+=c
    row+=[*clk,*shown,sf,*best,*last,cw,*pla,*order,tm,ew,we,br,al,lv,wt,*tab]
    cases.append(' '.join(map(str,row))); log.clear()
    for a,v in ((0x8166b,pl),(0x81711,tt),(0x81715,vs),(0x8162f,tr),(0x806a6,fr),(0x81139,cd),(0x82cfb,dl),(0x81615,sf),(0x81713,cw),(0x81619,tm),(0x816f5,ew),(0x82cab,we),(0x82cbd,br),(0x82c65,al),(0x816d9,lv),(0x82c71,wt),(0x82d03,0),(0x81617,0x57),(0x8162d,0),(0x8161b,0),(0x8162b,0),(0x82bf5,0),(0x82c51,0),(0x98540,0),(0x8164b,0),(0x82d1f,1),(0x82b03,0)): w(a,v)
    w(0x17efb4,0,4); w(0x806b6,0x80 if skip else 0,1)
    if tt and k%2: w(0x82d1f,0)
    for a,v in zip(RND,rnd): w(a,v,1)
    for i,c in enumerate(cars):
        w(0x80ec1+2*i,c[0]); w(0x80ef7+2*i,c[1])
        for q in range(4): w(0x80f09+4*i+q,c[2+q],1)
        w(0x80fe3+2*i,pla[i]); w(0x8106d+2*i,order[i])
    for a,d in ((0x815f1,clk),(0x815f7,shown),(0x81609,best),(0x8160f,last)): u.mem_write(a,bytes(d))
    u.mem_write(0x7d1c0,bytes(tab))
    w(STK,STOP,4); u.reg_write(UC_X86_REG_ESP,STK)
    for q in (UC_X86_REG_EAX,UC_X86_REG_EBX,UC_X86_REG_ECX,UC_X86_REG_EDX,UC_X86_REG_ESI,UC_X86_REG_EDI,UC_X86_REG_EBP): u.reg_write(q,0)
    done=[]
    h=u.hook_add(UC_HOOK_CODE,lambda uc,a,s,d:(done.append(1),uc.emu_stop()),begin=0x14394,end=0x14394)
    u.emu_start(0x13ff2,STOP); u.hook_del(h)
    o=[int(not done),r(0x82cfb)]+[r(a,1) for a in RND]
    for i in range(4): o+=[r(0x80ec1+2*i),r(0x80ef7+2*i)]+[r(0x80f09+4*i+q,1) for q in range(4)]
    by=lambda a:list(u.mem_read(a,6))
    o+=by(0x815f1)+by(0x815f7)+[r(0x81615)]+by(0x81609)+by(0x8160f)+[r(0x81713)]+[r(0x80fe3+2*i) for i in range(4)]+[r(0x8106d+2*i) for i in range(4)]+[r(a) for a in (0x81619,0x816f5,0x82cab,0x82cbd)]+log
    want.append(o)
    for e in [('ended',o[0])]+[(e,1) for e in log]: seen[e[0]]=seen.get(e[0],0)+e[1]
out=subprocess.run([sys.argv[2]],input='\n'.join(cases),capture_output=True,text=True); print(out.stderr[-600:])
got=[list(map(int,l.split())) for l in out.stdout.split('\n') if l]
bad=[i for i in range(len(want)) if i>=len(got) or got[i]!=want[i]]
print('cases',len(want),'different',len(bad)); print('seen',dict(sorted(seen.items(),key=str)))
for i in bad[:10]: print(cases[i].split()[:11],[(k,a,b) for k,(a,b) in enumerate(zip(want[i],got[i])) if a!=b][:8],want[i][64:],got[i][64:])
