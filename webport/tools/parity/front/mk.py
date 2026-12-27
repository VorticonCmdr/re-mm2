"""mk.py NAME 'tokens': write a key script. N = wait N frames; a name = tap that key; +x/-x hold or release; r:addr=v,.. = race outcome; b:SC,AS = typed key"""
import sys
import string
K=dict(esc=1,q=0x10,o=0x18,p=0x19,ent=0x1c,a=0x1e,up=0xa8,down=0xb0,left=0xab,right=0xad,f1=0x3b)
SC={c:i for i,c in list(enumerate('qwertyuiop',0x10))+list(enumerate('asdfghjkl',0x1e))+list(enumerate('zxcvbnm',0x2c))}
def write(name,toks):
    o=[]
    for t in toks.split():
        if t.isdigit(): o.append('f '+t)
        elif t.startswith('r:'): o.append('r '+' '.join(t[2:].split(',')))
        elif t.startswith('b:'): 
            for c in t[2:]: o+= ['b %x %x'%(({'_':0x39,'<':0xe,'$':0x1c}.get(c) or SC.get(c.lower(),2)),{'_':32,'<':8,'$':13}.get(c,ord(c))),'f 4']
        elif t[0]=='+': o.append('d %x'%K[t[1:]])
        elif t[0]=='-': o.append('u %x'%K[t[1:]])
        else: o+=['d %x'%K[t],'f 3','u %x'%K[t],'f 3']
    open(name+'.txt','w').write('\n'.join(o)+'\n')
if __name__=='__main__': write(sys.argv[1],' '.join(sys.argv[2:]))
