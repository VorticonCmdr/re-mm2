"""logcmp.py NAME: sounds, saves and race setups of both logs in the same form"""
import re,sys
n=sys.argv[1]
def orig():
    for l in open(n+'.log'):
        f,_,r=l.strip().partition(' '); 
        if r.startswith(('music','sfx')): k,v=r.split(); yield int(f),k,int(v,16)
        elif r=='stop': yield int(f),'stop'
        elif r.startswith('sample'): yield int(f),*r.split()
        elif r.startswith('write'): yield int(f),'write',re.split(r'[\\]',r)[-1].split('.')[0].lower()
        elif r.startswith('bonus'): yield 'race',int(re.search(r'track=(\d+)',r)[1]),True
        elif r.startswith('race'):
            d=dict(x.split('=') for x in r.split()[1:]); tt=d['tt']=='1'
            yield 'race',int(d['track']),False,int(d['players']),d['vs']=='1',tt,int(d['laps']) if tt else 0,d['early']=='1',d['wait']=='1',d['team']=='1',int(d['level']),d['drivers'],d['demo']=='1',d['cpu'] if (d['players']=='1' and not tt) or d['vs']=='1' else 0,int(d['turn']) if tt else 0
def port():
    exe=open('gamefiles/_MM2_.EXE','rb').read()
    for l in open(n+'.plog'):
        f,_,r=l.strip().partition(' '); f=int(f)
        m=re.match(r'(Music|Sfx)\((\d+)\)',r)
        if m: yield f,m[1].lower(),int(m[2])
        elif r=='Stop': yield f,'stop'
        elif r.startswith('Sample'): yield f,'sample',*re.findall(r'\d+',r)
        elif r.startswith('write'): yield f,'write',r.split()[1].split('/')[-1].split('.')[0].lower()
        elif r.startswith('RaceSetup'):
            g=lambda k:re.search(r'\b'+k+r': (\[[^\]]*\]|[^,}]*)',r)[1]
            if g('bonus')=='true': yield 'race',int(g('track')),True; continue
            tt=g('time_trial')=='true'; vs=g('against_cpu')=='true'; pl=int(g('num_players'))
            import struct
            c=[int(x) for x in re.findall(r'-?\d+',re.search(r'cpu_values: (\[\[.*?\]\])',r)[1])]
            yield 'race',int(g('track')),False,pl,vs,tt,int(g('laps')) if tt else 0,g('early_win_allowed')=='true',g('wait_for_third')=='true',g('team_mode')=='true',int(g('level')),g('drivers').strip('[]').replace(' ',''),'demo_frames: Some' in r,('cpu',c) if (pl==1 and not tt) or vs else 0,int(re.search(r'turn: \((\d+)',r)[1]) if tt else 0
import struct
exe=open('gamefiles/_MM2_.EXE','rb').read()
def cpu(a,k): return struct.unpack_from('<%dh'%k,exe,int(a,16)+0x11200)
a,b=list(orig()),list(port())
# races of their own, as the port reports them after the wait
a,b=[[x for x in l if x[0]!='race']+[x for x in l if x[0]=='race'] for l in (a,b)]; bad=0; races=0
for x,y in zip(a,b):
    ok=x==y
    if x[0]=='race' and y[0]=='race':
        races+=1
        if len(x)>5 and len(y)>5 and y[13]:
            k=9 if x[4] else 27
            ok=x[:13]==y[:13] and x[14]==y[14] and list(cpu(x[13],k))==y[13][1][:k]
    if not ok: bad+=1; print(' orig',x,'\n port',y)
    if bad>5: break
print('events',len(a),len(b),'races',races,'different',bad)
