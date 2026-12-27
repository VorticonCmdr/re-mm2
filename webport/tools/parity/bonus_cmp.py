"""bonus_cmp.py ORIG.pkl PORT: each picture of the original against the port's nearest frames."""
import sys,pickle,struct
o=pickle.load(open(sys.argv[1],'rb')); d=open(sys.argv[2],'rb').read(); F=[];i=0
while i<len(d):
    x,y,w,h=struct.unpack_from('<4i',d,i); F.append((x,y,w,h,d[i+16:i+16+w*h*3])); i+=16+w*h*3
for t,(w,h,rgb,v) in o.items():
    q=bytes(b>>2 for b in rgb); best=[]
    for n in range(max(0,t-6),min(len(F),t+12)):
        x,y,a,b,p=F[n]
        if (a,b)!=(w,h): continue
        bad=[k//3 for k in range(0,len(p),3) if max(abs(p[k+j]-q[k+j]) for j in range(3))>1]
        best.append((len(bad),n,x,y,bad))
    if not best: print(t,'no frame'); continue
    b=min(best); B=b[4]
    print(f"tick {t} car {v['x']},{v['y']}: port frame {b[1]} car {b[2]},{b[3]}: {b[0]} px differ", (min(k%w for k in B),min(k//w for k in B),max(k%w for k in B),max(k//w for k in B)) if B else '')
