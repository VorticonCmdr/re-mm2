"""Run play_sfx (0x19954), play_speech (0x198b2), stop_sounds (0x19ab7), stop_effect_channel (0x19b2a),
update_engine_sounds (0x365f9) and update_skid_sound (0x36a47) on random states, in the original machine
code down to the calls of the sound library, and compare with crates/mm2_core/examples/sound_check.rs.
Usage: python emu.py FLAT_BIN SOUND_CHECK GAME_DIR SEED COUNT   (needs unicorn; FLAT_BIN is loaded at 0x10000)"""
import random,subprocess,sys
from unicorn import *; from unicorn.x86_const import *
f=open(sys.argv[1],'rb').read()
u=Uc(UC_ARCH_X86,UC_MODE_32); u.mem_map(0,0x400000); u.mem_write(0x10000,f)
STK=0x3f0000; STOP=0x300000
R=random.randrange; C=random.choice; random.seed(int(sys.argv[4]))
def w(a,v,n=2): u.mem_write(a,(v&(256**n-1)).to_bytes(n,'little'))
def r(a,n=2): return int.from_bytes(u.mem_read(a,n),'little')
reg=lambda q: u.reg_read(q)&0xffffffff
log=[]
# sound_play (0x47f40): channel eax, sample edx, volume ebx, period ecx. sound_set_period: eax, edx.
def play(*_): log.append((1,reg(UC_X86_REG_EAX)-4,reg(UC_X86_REG_EDX),reg(UC_X86_REG_EBX),reg(UC_X86_REG_ECX)))
def pitch(*_): log.append((2,reg(UC_X86_REG_EAX)-4,reg(UC_X86_REG_EDX)))
for a,h in ((0x47f40,play),(0x47d60,pitch)): u.mem_write(a,b'\xc3'); u.hook_add(UC_HOOK_CODE,h,begin=a,end=a)
def run(at,ax=0):
    w(STK,STOP,4); u.reg_write(UC_X86_REG_ESP,STK)
    for q in (UC_X86_REG_EBX,UC_X86_REG_ECX,UC_X86_REG_EDX,UC_X86_REG_ESI,UC_X86_REG_EDI,UC_X86_REG_EBP): u.reg_write(q,R(1<<16))
    u.reg_write(UC_X86_REG_EAX,ax); u.emu_start(at,STOP)
OPS=(0x19954,0x198b2,0x19ab7,0x19b2a,0x365f9,0x36a47)
skid=0x75a18; cases=[];want=[];seen={}
for a in (0x17efc4,): w(a,4,4)
w(0x65d34,6,4); w(0x65d38,0x10,4)
for k in range(int(sys.argv[5])):
    en,demo,act,big,sp=R(12)>0,R(12)==0,R(12)>0,R(3)>0,R(5)>0
    cur=5 if big else C((0,1,2,2,2,3,4))
    ec=R(6); eng=[R(2) for _ in range(4)]; ids=[R(0x100) for _ in range(4)] if R(2) else [177,178,179,180]
    sc=R(6); tr=R(60); pl=R(4)+1; car=C((0,0,R(pl)+1)); ro=C((0,0,0,0,1)); ew=C((0,0,0,0,9)); sd=C((0,0,0,5)); rnd=[R(256) for _ in range(3)]
    for a,v in ((0x82bf5,demo),(0x82c1d,act),(0x8113b,ec),(0x82c0d,car>0),(0x82c0f,sc),(0x82c11,car),(0x8166b,pl),(0x8162f,tr),(0x8161b,ro),(0x816f5,ew),(0x82cfb,sd),(0x81635,0),(0x82cb1,0),(0x82c13,f[skid-0x10000+tr]),(0x81711,0),(0x8170d,1)): w(a,int(v))
    for a,v in ((0x65d30,en),(0x17efcc,big),(0x65d3c,cur),(0x17efa0,sp),(0x65d40,0),(0x65d44,0),(0x65d48,0)): w(a,int(v),4)
    for i in range(4): w(0x8264d+2*i,eng[i]); w(0x82645+2*i,ids[i])
    for i in range(3): w(0x806c4+i,rnd[i],1)
    row=[int(v) for v in (en,demo,act,big,cur,sp,ec,*eng,*ids,sc,tr,pl,car,ro,ew,sd,*rnd)]; o=[]; n=8; row.append(n)
    for _ in range(n):
        for i in range(4):
            ang=R(0x400); c=[C((0,8,31,32,R(70))),C((0,0,0,R(60))),C((0,0x28,0x29,R(500),R(900))),C((0,1,1,1)),(ang+C((0,0x13,0x14,0x31,0x32,-0x32,-0x33,-0x14,-0x13,R(0x400))))&0xffff,ang]
            row+=c
            for a,v in zip((0x80dfb,0x80ed3,0x80e1f,0x80f75,0x80eaf,0x80e0d),c): w(a+2*i,v)
        op=C((0,0,0,1,2,3,4,4,4,5,5,5)); arg={0:R(0x100),1:R(0x13c),3:R(6)}.get(op,0)
        log.clear(); run(OPS[op],arg); row+=[op,arg,len(log)]
        for l in log: row+=l; seen[('play','stop','pitch')[(l[0]-1)*2 or (l[2]==0)]]=seen.get(('play','stop','pitch')[(l[0]-1)*2 or (l[2]==0)],0)+1
        o+=[r(0x8113b),r(0x82c0d),r(0x82cfb)]+[r(0x8264d+2*i) for i in range(4)]+[r(0x806c4+i,1) for i in range(3)]+[r(0x65d40,4),r(0x65d44,4),r(0x65d48,4),1]
        seen['op%d'%op]=seen.get('op%d'%op,0)+1
    cases.append(' '.join(map(str,row))); want.append(o)
out=subprocess.run([sys.argv[2],sys.argv[3]],input='\n'.join(cases),capture_output=True,text=True); print(out.stderr[-600:])
got=[list(map(int,l.split())) for l in out.stdout.split('\n') if l]
bad=[i for i in range(len(want)) if i>=len(got) or got[i]!=want[i]]
print('cases',len(want),'requests',len(want)*8,'different',len(bad)); print('seen',dict(sorted(seen.items())))
names='effect_channel skid_on delay e1 e2 e3 e4 r1 r2 r3 channel sample period voices'.split()
for i in bad[:8]:
    if i<len(got):
        d=[k for k in range(len(want[i])) if got[i][k]!=want[i][k]][0]; print(i,'request',d//14,names[d%14],'original',want[i][d],'port',got[i][d],cases[i].split()[:21])
