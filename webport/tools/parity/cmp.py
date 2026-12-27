import json,sys
O=json.load(open(sys.argv[1])); L=open(sys.argv[2]).read().split('\n'); H=L[0].split('\t'); P=[dict(zip(H,l.split('\t'))) for l in L[1:]]
n=min(len(O),len(P)); ok=0
W='x y dir state travel speed slide turn_ctr progress height vspeed laps_left on_screen surface spin slippery'.split()
def show(name,o,p):
    global ok
    bad=[i for i in range(n) if o(i)!=p(i)]
    if not bad: ok+=1
    else: print(f'{name:13} first diff tick {bad[0]:3} orig {o(bad[0])} port {p(bad[0])}  ({len(bad)}/{n})')
show('rng',lambda i:O[i]['rng'][0].to_bytes(3,'little').hex(),lambda i:P[i]['rng'])
show('freeze',lambda i:O[i]['start_freeze'][0],lambda i:int(P[i]['start_freeze']))
show('race_frame',lambda i:O[i]['race_frame'][0]&65535,lambda i:int(P[i]['race_frame'])&65535)
for c in range(4):
    for f in W:
        m=255 if f=='surface' else 65535
        show(f'c{c}_{f}',lambda i:O[i][f][c]&m,lambda i:int(P[i][f'c{c}_{f}'])&m)
total=3+4*len(W)
import os
for k,f in enumerate('clk_min clk_ten clk_sec clk_sub'.split()):
    if f in O[0]: total+=1; show(f,lambda i:O[i][f][0]&255,lambda i:int(P[i][f]))
if os.path.exists(sys.argv[2]+'.vars') and 'fin' in O[0]:
    F=[l.split(' ')[8].split(',') for l in open(sys.argv[2]+'.vars').read().split('\n')]
    N='timer early_win won_early brake shown_for ew_allowed level third place1 place2 place3 place4 first second third fourth'.split()+[f'clock{i}' for i in range(12)]
    for k,f in enumerate(N): total+=1; show('fin_'+f,lambda i:O[i]['fin'][k],lambda i:int(F[i][k]))
if os.path.exists(sys.argv[2]+'.vars') and 'track_vars' in O[0]:
    V=[l.split(' ') for l in open(sys.argv[2]+'.vars').read().split('\n')]
    for k,f in enumerate('speech_delay collision_delay conveyor river wind_x wind_y snd_state'.split()):
        total+=1; show(f,lambda i:O[i][f],lambda i:int(V[i][k]))
    for w in range(256):
        total+=1; show(f'var{w} (0x{0x811e3+2*w:x})',lambda i:int(O[i]['track_vars'][4*w+2:4*w+4]+O[i]['track_vars'][4*w:4*w+2],16),lambda i:int(V[i][7][4*w+2:4*w+4]+V[i][7][4*w:4*w+2],16))
print('fields identical over',n,'ticks:',ok,'of',total)
