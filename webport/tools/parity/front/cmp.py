"""cmp.py NAME [offset]: compares NAME.fr (original) with NAME.pfr (port), displayed colours; prints runs of different frames"""
import sys; from frames import *
n=sys.argv[1]; off=int(sys.argv[2]) if len(sys.argv)>2 else 0
a,b=read(n+'.fr'),read(n+'.pfr'); print(len(a),len(b),'frames')
rgb={}
def im(f):
    k=id(f)
    if k not in rgb:
        if len(rgb)>16: rgb.clear()
        rgb[k]=(f,f[1][f[2]])
    return rgb[k][1]
runs=[];eq=0;m=min(len(a),len(b)-off)
for i in range(m):
    x,y=a[i],b[i+off]
    black=not im(x).any() and not im(y).any()
    d=0 if black else -1 if x[0]!=y[0] else 0 if x is y else int((im(x)!=im(y)).any(2).sum())
    if d==0: eq+=1
    if d!=0:
        if runs and runs[-1][1]==i-1: runs[-1][1]=i; runs[-1][2]=max(runs[-1][2],d)
        else: runs.append([i,i,d])
print('equal',eq,'of',m); 
for r in runs[:25]: print('differs',*r)
