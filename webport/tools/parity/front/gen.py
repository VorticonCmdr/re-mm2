import random,sys
from mk import write
D='down 10 '
def out(R,mode):
    o=[1,2,3,4]; R.shuffle(o)
    if mode in('chal','league') and R.random()<.75: o.remove(1); o.insert(R.choice([0,0,0,1]),1)
    w={0x8106d+2*i:o[i] for i in range(4)}
    pl=[0,2,4,6]; R.shuffle(pl)
    for i in range(4): w[0x80fe3+2*i]=pl[i]
    n={'t3':3,'t4':4,'s3':3,'s4':4}.get(mode,2)
    w[0x8162d]=R.randint(1,n) if mode!='h2h' else (1 if R.random()<.85 else 2)
    if mode in('chal','bonus') and R.random()<.2: w[0x816f5]=1
    if mode in('chal','h2h') and R.random()<.5: w[0x2000000]=1
    c=[1,2,3,4][:max(n,2)]; R.shuffle(c)
    w[0x8161d]=c[0]-1; w[0x81621]=c[0]; w[0x8161f]=c[-1]
    if n==4: w[0x81625]=c[1]; w[0x81623]=c[2]
    if n>=3:
        for i in range(n): w[0x80d0b+2*i]=R.randint(2,11)
    w[0x80d09]=R.randint(1,7)
    if mode=='tt':
        for a in (0x815f1,0x81609):
            t=[R.choice([0,0,0,1,2,4]),R.randint(0,5),R.randint(0,9),R.randint(0,9),R.randint(0,9)]
            if R.random()<.1: t=[4,5,9,9,9]
            for i,v in enumerate(t): w[0x1000000+a+i]=v
    return 'r:'+','.join('%x=%d'%(a,v) for a,v in w.items())+' '
PICK='ent 40 down 12 ent 60 '      # driver, no new name
def make(name,mode,seed,start,taps,races=60,esc=False):
    R=random.Random(seed)
    s=''.join(out(R,mode) for _ in range(races))+start
    for _ in range(taps):
        s+= 'ent %d '%R.choice([30,70,130,250]) if R.random()<.8 or not esc else R.choice(['left','right','down','up'])+' %d '%R.choice([20,60])
    write(name,s)
M='160 '
if __name__=='__main__':
    one=M+'ent 80 ent 80 '
    make('challenge1','chal',1,one+'ent 80 '+PICK,250)
    make('challenge2','chal',2,one+'ent 80 down 20 down 20 '+PICK,250)
    make('h2h1','h2h',3,one+D+'ent 80 up 20 '+PICK,300)
    make('h2h2','h2h',4,one+D+'ent 80 up 20 '+PICK,300)
    make('league1','league',5,one+D*2+'ent 80 up 20 '+PICK,200)
    make('league2','league',6,one+D*2+'ent 80 down 40 '+PICK,300,esc=True)
    for n in (2,3,4,5):
        m=M+D*(n-1)+'ent 80 ent 80 '
        k=min(n,4); t='s%d'%k
        make('single%d'%n,t,10+n,m+'ent 80 '+PICK*k,80,esc=True)
        for c in range(3): make('tour%d%d'%(n,c),t,20+n*3+c,m+D+'ent 40 '+D*c+'ent 80 '+PICK*k,120)
        if n<5: make('trial%d'%n,'tt',40+n,m+D*2+'ent 80 '+PICK*k,120,esc=True)
    make('trial1','tt',50,one+D*3+'ent 80 '+PICK,150,esc=True)
    make('trial1b','tt',51,one+D*3+'ent 80 '+PICK,250,esc=True)
    for i,c in enumerate((0,1,4,5,8,12)): make('party%d'%c,'s2',60+i,M+D*5+'ent 80 '+D*c+'ent 80 '+PICK*(c+4),260)
    make('stats','s2',70,M+D*6+'ent 60 ent 100 down 40 down 40 up 40 up 40 up 80 ent 100 ',3)
    make('names','s2',71,M+D+'ent 80 ent 80 ent 80 ent 40 ent 60 b:Val<n_1!Xyzz$ 80 ent 40 ent 60 b:$ 60 ent 40 ',40)
