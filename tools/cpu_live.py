#!/usr/bin/env python3
"""Compare 900 decisions of the CPU drivers in a real race with the rules in cpu-drivers.md.

Start a challenge first; the script presses Enter until a race runs. It stops the game with a breakpoint where
cpu_choose_controls returns, removes it at the end and lets the game run on. See dosbox_race.py for the set-up.
"""
import sys,time,struct
sys.dont_write_bytecode=True; 
import dosbox_race as r, live_checks as l
def started():
    a=r.get('race_frame'); time.sleep(.15); return 0<r.get('race_frame')-a<60
T=time.time()
while time.time()-T<45:
    if started() and not r.get('start_countdown') and r.get('continue_race') and r.get('track_number')<55 and r.get('race_frame')<2500 and not r.get('race_result') and r.get('car_laps_left',3)>0 and r.get('round_over')==0: break
    if not started(): r.key('enter')
    time.sleep(.3)
tr=r.get('track_number'); print('track',tr,'frame',r.get('race_frame'),'players',r.get('num_players'))
# restart table of this track, from the running game
p=struct.unpack('<I',r.read_many((r.adr('respawn_line_table')+4*tr,4))[0])[0]
tab=[]
if p:
    b=r.read_many((p,14*20))[0]
    for i in range(20):
        w=struct.unpack_from('<7h',b,14*i)
        if w[0]<0: break
        tab.append(w)
print('restart table',tab)
mp=struct.unpack('<I',r.read_many((r.adr(0x162a10),4))[0])[0]; mw,mh,sz=r.get('map_width'),r.get('map_height'),struct.unpack('<I',r.read_many((r.adr(0x80d71),4))[0])[0]
tiles=r.read_many((mp+4+sz,mw*mh))[0]; print('map',mw,mh)
s16=lambda v:v-65536 if v>32767 else v
def rule(tile,h,d,ang,sp,last,bf,bl,bs,st):
    k=0x11; w=tile
    if tile>0x20:
        w=tile-0x20
        if tr in(0x2d,0x2e): k=(k|2)&0xfe
        elif sp>0xa0: k=0
    e=((w-1)*32)-(((d&31)*32) if h else ang)
    if e<-512: e+=1024
    if e>512: e-=1024
    k|=8 if e>=0 else 4; a=e; b=last
    if sp>bf:
        if a>(lambda v:v-65536 if v>32767 else v)(((bl-sp)&0xffff)>>1): k=k&0xef|0x40
        elif b-a>10: k&=0xef
    if w-1==d and a<st: k&=0xf3
    if not(w-1==d and a>=st) and w-1 not in(0,8,16,24) and sp>bs: k&=0xef
    if 0x160<((d*32-ang)&0x3ff)<0x2a0: k=0x10
    return k,e

SEG=352; OFF=0x35aba+0x1d9000; c=r.call
print('pause',c('POST','/api/v1/debug/pause')); sid=0
b=c('POST','/api/v1/debug/breakpoints',dict(type='execute',segment=SEG,offset=OFF)); print(__import__("json").dumps(b)[:200])
bid=b.get('id') or b.get('breakpoint',{}).get('id')
good=0; bad=[]; seen={}; cars={}; end=time.time()+45; sid=None
try:
    while time.time()<end and good+len(bad)<900:
        sid=c('POST','/api/v1/debug/continue')['resumed_from_stop_id']
        t0=time.time(); S=None
        while time.time()-t0<3:
            q=c('GET','/api/v1/debug/status')
            if q['debugging'] and q['stop']['stop_id']>sid: S=q['stop']; break
        if not S: print('no stop'); break
        esp=S['registers']['esp']
        ret,=struct.unpack('<I',r.read_many((esp,4))[0]); car={0x35585:1,0x356c6:2,0x357d5:3}.get(max((a for a in(0x35490,0x35585,0x356c6,0x357d5) if a+0x1d9000<ret),default=0),0)
        d,an,sp,h,lim,err,la,k,cx,cy=l.words((0x80df9,1),(0x80e1d,1),(0x80e2f,1),(0x80ee3,1),(0x816a7,4),('cpu_error',1),('cpu_last_error',4),(0x806be,1),('car_x',4),('car_y',4))
        x,y=cx[car]+16,cy[car]+16; t=tiles[(x>>5)*mh+(y>>5)]
        if t==0 or t>64: continue
        kk,e=rule(t,h[0],d[0],an[0],s16(sp[0]),s16(la[car]),*[s16(z) for z in lim]); g=k[0]&255
        seen[hex(g)]=seen.get(hex(g),0)+1; cars[car+1]=cars.get(car+1,0)+1
        if kk==g and e==s16(err[0]): good+=1
        else: bad.append((car+1,t,hex(kk),e,hex(g),s16(err[0]),s16(sp[0]),h[0],d[0],an[0],s16(la[car]),lim))
finally:
    c('DELETE','/api/v1/debug/breakpoints'); 
    print('resume',c('POST','/api/v1/debug/continue').get('status'))
print('decisions',good+len(bad),'same',good,'different',len(bad),'cars',cars,'keys',seen); print(bad[:6])
