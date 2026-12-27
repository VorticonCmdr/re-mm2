"""Run build_course_track (0x2ddf4) of the original on course files and compare the map, the tile
pictures, the position and restart tables, the cars and the camera with examples/course_check.rs.
Usage: python emu.py FLAT_BIN COURSE_CHECK GAME_DIR COURSE...   (needs unicorn; FLAT_BIN is loaded at 0x10000)"""
import subprocess,sys
from unicorn import *; from unicorn.x86_const import *
flat=open(sys.argv[1],'rb').read(); tool,game,files=sys.argv[2],sys.argv[3],sys.argv[4:]
HEADER=0x304c; BLOCK=0x400000; STOP=0x700000; STK=0x7f0000
u=Uc(UC_ARCH_X86,UC_MODE_32); u.mem_map(0,0x800000)
def w(a,v,n=2): u.mem_write(a,(v&(256**n-1)).to_bytes(n,'little'))
def r(a,n=2): return int.from_bytes(u.mem_read(a,n),'little')
def call(a):
    w(STK,STOP,4); u.reg_write(UC_X86_REG_ESP,STK); u.reg_write(UC_X86_REG_EAX,0); u.emu_start(a,STOP)
# Loading, sprites and video registers are not part of the comparison.
SKIP=(0x18e25,0x190a7,0x18f9a,0x1072d,0x10634)
# build_planar_tiles (0x108e3) rearranges the pixels, so take them as it starts.
tiles=[]
u.hook_add(UC_HOOK_CODE,lambda *_:tiles.append(bytes(u.mem_read(BLOCK+0x314,0x5f000))),begin=0x108e3,end=0x108e3)
def original(path,players,tt,laps):
    d=open(path,'rb').read(); u.mem_write(0x10000,flat+bytes(0x3f0000-len(flat)))
    for a in SKIP: u.mem_write(a,b'\xc3')
    u.mem_write(0xb0354,d[:HEADER]); w(0x7f674,BLOCK,4)
    pic=b''.join(bytes([d[i]])*d[i+1] for i in range(HEADER,len(d)-1,2))
    u.mem_write(BLOCK+0x314,pic+bytes(0x5f000-len(pic)))
    w(0x82cc9,320); w(0x82ccb,224); w(0x8162f,0x36); w(0x8166b,players); w(0x81711,tt); w(0x82b03,laps); w(0x81715,0)
    call(0x2d704); n=r(0x82cd9)
    call(0x2ddf4)
    out=n.to_bytes(2,'little')+bytes(u.mem_read(0xa6b50,75*75*4))+bytes(u.mem_read(BLOCK+0x5dfe8,5000))+bytes(u.mem_read(0x1621f8,2000))
    out+=tiles[-1]
    for c in range(4):
        for a in (0x80dc5,0x80dd7,0x80de9,0x80dfb,0x80ec1,0x80ef7,0x80e79,0x80e8b,0x80e9d,0x80e67,0x80e55): out+=bytes(u.mem_read(a+2*c,2))
    return out+bytes(u.mem_read(0x80d99,4))
PARTS=(('length',2),('picture layer',11250),('surface layer',11250),('positions',5000),('restarts',2000),('tile pixels',0x5f000),('cars',88),('camera',4))
bad=0; total=0
for players,tt,laps in ((1,1,3),(1,1,1),(2,0,3),(3,0,3),(4,0,3)):
    got=subprocess.run([tool,game,str(players),str(tt),str(laps),*files],capture_output=True,text=True)
    if got.returncode: sys.exit(got.stderr)
    for path,line in zip(files,got.stdout.split()):
        a,b=original(path,players,tt,laps),bytes.fromhex(line); at=0; total+=1; diff={}
        assert len(a)==len(b)
        for name,n in PARTS:
            k=[i for i in range(n) if a[at+i]!=b[at+i]]
            if k: diff[name]=(len(k),[(i,a[at+i],b[at+i]) for i in k[:4]])
            at+=n
        if diff: bad+=1; print(path.split('/')[-1],players,tt,diff)
print('races',total,'different',bad)
