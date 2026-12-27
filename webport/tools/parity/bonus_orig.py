"""bonus_orig.py TRACK OUT TICK...: the original's bonus race (Q held), screen and car at these ticks."""
import sys,struct,time,urllib.request,pickle,os
os.environ.setdefault('DOSBOX_URL','http://127.0.0.1:8388')
sys.path.insert(0,'/Users/valentin/projects/dosgames/mm2/docs/tools'); sys.dont_write_bytecode=True
import dosbox_race as r
track,out=int(sys.argv[1]),sys.argv[2]; want=set(map(int,sys.argv[3:])); C=0x1d9000
if r.get('menu_selection')!=0: sys.exit('not on first menu item')
code=C+0x13da8
import base64
def write(at,b): r.call('POST','/api/v1/batch',{'ops':[dict(op='mem_write',offset=at,data=base64.b64encode(b).decode())]})
r.put('track_number',0)
for _ in range(40):
    r.key('enter'); time.sleep(.7)
    if r.get('track_number'): break
write(code,b'\xe9'+struct.pack('<i',0x149d0-0x13da8-5))
r.put('track_number',track); r.key('enter'); time.sleep(1.5); r.put('track_number',track)
cs=r.call('GET','/api/v1/cpu/state')['registers']['cs']
r.call('POST','/api/v1/debug/breakpoints',{'type':'execute','segment':cs,'offset':C+0x14bb1})
r.key('enter'); stop=0; res={}
for i in range(max(want)+1):
    for _ in range(6):
        s=r.call('GET',f'/api/v1/debug/wait?since_stop_id={stop}&timeout_ms=10000')
        if s.get('satisfied'): break
    else: print('no stop at tick',i); break
    stop=s['stop_id']
    write(r.adr(0x17eef0),b'\1')
    if i in want:
        q=urllib.request.urlopen(r.URL+'/api/v1/video/frame?format=raw',timeout=30).read()
        W,H,p,pf,pc=struct.unpack_from('<IIiBH',q); b=q[15+3*pc:]; n=p//W
        rgb=b''.join(bytes((b[k+2],b[k+1],b[k])) for k in range(0,W*H*n,n))
        a=lambda x:struct.unpack('<h',r.read_many((r.adr(x),2))[0])[0]
        res[i]=(W,H,rgb,{'track':a(0x8162f),'x':r.get('car_x'),'y':r.get('car_y'),'camx':a(0x80d99),'camy':a(0x80d9b),'wait':a(0x816f3),'hit':a(0x816ed),'frame':a(0x806a6)}); print(i,W,H,res[i][3],flush=True)
    r.call('POST','/api/v1/debug/continue',{})
pickle.dump(res,open(out,'wb'))
