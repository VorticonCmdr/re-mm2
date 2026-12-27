import struct,sys,numpy as np,zlib
def read(fn):
    "list of (h, palette 256x3, pixels h x 320); unchanged frames repeat the object"
    b=open(fn,'rb').read(); p=0; out=[]; last=None
    while p<len(b):
        if b[p]==0: out.append(last); p+=1; continue
        h=struct.unpack_from('<H',b,p+1)[0]; p+=3
        pal=np.frombuffer(b,np.uint8,768,p).reshape(256,3); px=np.frombuffer(b,np.uint8,320*h,p+768).reshape(h,320); p+=768+320*h
        last=(h,pal,px); out.append(last)
    return out
def png(fr,fn,scale=1):
    h,pal,px=fr; rgb=(pal[px].astype(int)*255//63).astype(np.uint8)
    if scale>1: rgb=rgb.repeat(scale,0).repeat(scale,1)
    hh,ww=rgb.shape[:2]; raw=b''.join(b'\0'+rgb[y].tobytes() for y in range(hh))
    c=lambda t,d: struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    open(fn,'wb').write(b'\x89PNG\r\n\x1a\n'+c(b'IHDR',struct.pack('>IIBBBBB',ww,hh,8,2,0,0,0))+c(b'IDAT',zlib.compress(raw))+c(b'IEND',b''))
def sheet(frs,fn,cols=4):
    ims=[]
    for f in frs:
        h,pal,px=f; a=np.zeros((240,320,3),np.uint8); a[:h]=(pal[px].astype(int)*255//63); ims.append(a)
    while len(ims)%cols: ims.append(np.zeros((240,320,3),np.uint8))
    rgb=np.concatenate([np.concatenate(ims[i:i+cols],1) for i in range(0,len(ims),cols)],0)
    hh,ww=rgb.shape[:2]; raw=b''.join(b'\0'+rgb[y].tobytes() for y in range(hh))
    c=lambda t,d: struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    open(fn,'wb').write(b'\x89PNG\r\n\x1a\n'+c(b'IHDR',struct.pack('>IIBBBBB',ww,hh,8,2,0,0,0))+c(b'IDAT',zlib.compress(raw))+c(b'IEND',b''))
