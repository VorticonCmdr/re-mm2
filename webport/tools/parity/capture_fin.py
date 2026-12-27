"""Capture the original's state once per update_race entry, from the first tick of a race."""
import sys,struct,json,time,re
sys.path.insert(0,'/Users/valentin/projects/dosgames/mm2/docs/tools')
import dosbox_race as r
track,ticks,out=int(sys.argv[1]),int(sys.argv[2]),sys.argv[3]
CTL=open(sys.argv[4],'rb').read() if len(sys.argv)>4 else None
BP=0x13ff2+0x1d9000
src=open('/Users/valentin/projects/dosgames/mm2/webport/crates/mm2_core/src/trace.rs').read()
MAP=[(n,int(a,16),int(s),int(w)) for n,a,s,w in re.findall(r'name: "(\w+)", addr: (0x[0-9a-f]+), stride: (\d+), width: (\d+)',src)]
LO,HI=0x80600,0x82e00
import os
POKES=[tuple(int(v,0) for v in p.split(':')) for p in os.environ.get('POKES','').split(',') if p]
FIN=[(0x81619,2),(0x816f5,2),(0x82cab,2),(0x82cbd,2),(0x81615,2),(0x82c65,2),(0x816d9,2),(0x82c71,2)]+[(0x80fe3+2*i,2) for i in range(4)]+[(0x8106d+2*i,2) for i in range(4)]+[(0x815f1+i,1) for i in range(12)]
if r.get('menu_selection')!=0: sys.exit('not on first menu item')
r.put('track_number',0)
for _ in range(40):
    r.key('enter'); time.sleep(.7)
    if r.get('track_number'): break
r.put('track_number',track); r.key('enter'); time.sleep(1.5)
r.put('track_number',track)
cs=r.call('GET','/api/v1/cpu/state')['registers']['cs']
r.call('POST','/api/v1/debug/breakpoints',{'type':'execute','segment':cs,'offset':BP})
r.key('enter')
stop=0; rows=[]
for i in range(ticks+1):
    for _ in range(6):
        s=r.call('GET',f'/api/v1/debug/wait?since_stop_id={stop}&timeout_ms=10000')
        if s.get('satisfied'): break
    else: print('no stop at tick',i); break
    stop=s['stop_id']
    m=r.read_many((r.adr(LO),HI-LO))[0]
    d={'tick':i,'eip':s['linear_eip'],'track':r.get('track_number')}
    for n,a,st,wd in MAP:
        d[n]=[int.from_bytes(m[a-LO+c*st:a-LO+c*st+wd],'little') for c in range(4 if st else 1)]
    d['raw']=m.hex() if i<2 else None
    d['track_vars']=m[0x811e3-LO:0x813e3-LO].hex()
    for n,a in (('speech_delay',0x82cfb),('collision_delay',0x82cf9),('conveyor',0x8169b),('river',0x81679),('wind_x',0x81671),('wind_y',0x81675),('snd_state',0x8170d),('round_over',0x8161b)):
        d[n]=int.from_bytes(m[a-LO:a-LO+2],'little')
    d['fin']=[int.from_bytes(m[a-LO:a-LO+n],'little') for a,n in FIN]
    for t,a,v in POKES:
        if t==i: r.put(a,v)
    if CTL and 1<=i<=len(CTL): r.put(0x806b6,CTL[i-1])
    rows.append(d); r.call('POST','/api/v1/debug/continue',{})
json.dump(rows,open(out,'w'))
print('captured',len(rows),'track',rows[0]['track'] if rows else None)
for d in rows[:3]+rows[-2:]:
    print(d['tick'],'frame',d['race_frame'],'rng %06x'%d['rng'][0],'freeze',d['start_freeze'],'x',d['x'],'y',d['y'],'dir',d['dir'],'state',d['state'],'speed',d['speed'],'laps',d['laps_left'])
f=[d['race_frame'][0] for d in rows]; print('frame steps other than 1:',[(i,f[i],f[i+1]) for i in range(len(f)-1) if f[i+1]-f[i]!=1][:10])
