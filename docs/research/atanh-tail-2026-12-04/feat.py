import json,collections,struct,sys
from fractions import Fraction as Fr
def f(h): return struct.unpack('>d',bytes.fromhex(h))[0]
def bits(x): return struct.unpack('>Q',struct.pack('>d',x))[0]
def ulp(x): 
    b=bits(abs(x)); return Fr(struct.unpack('>d',struct.pack('>Q',b+1))[0])-Fr(abs(x))
def rn(fr,prec=53):
    # round fraction to prec bits nearest-even
    if fr==0: return Fr(0)
    s=1 if fr>0 else -1; a=abs(fr)
    e=a.numerator.bit_length()-a.denominator.bit_length()
    if Fr(2)**e>a: e-=1
    q=Fr(2)**(e-prec+1); n=a/q; fl=n.numerator//n.denominator; r=n-fl
    if r>Fr(1,2) or (r==Fr(1,2) and fl&1): fl+=1
    return s*fl*q
def st(fr): return rn(rn(fr,64),53)
rows=json.load(open('rows_m.json'))
out=[]
for x in rows:
    if not ((x['m']==0 and x['even_hi']) or x['m']==1): continue
    if x['k']>10: continue
    u=Fr(f(x['u'])); q=st(2+u); v=abs(st(rn(u/q,64))); w=st(v*v)
    tail=Fr(0); pw=v; res=[]; 
    for j in range(1,60):
        pe=rn(pw*w,64); pwn=st(pe); term=rn(pe/(2*j+1),64); ex=tail+term; nx=st(ex)
        if nx==tail: break
        res.append(( float((nx-ex)/ulp(float(nx))), float((pwn-pe)/ulp(float(pwn))), float(term/ulp(float(nx))) ))
        tail=nx; pw=pwn
    assert bits(float(tail))==int(x['tail'],16), (x['u'])
    out.append(dict(m=x['m'],hi=x['hi'],res=res,k=x['k'],rw=float((w-v*v)/ulp(float(w))), u=x['u'], eo=x['eo'], nterms=len(res), tail=x['tail']))
json.dump(out,open('feat.json','w'))
for mm in (0,1):
  print("m =",mm)
  for o in sorted([o for o in out if o['m']==mm],key=lambda o:o['res'][0][0]):
    print('LO' if not o['hi'] else '  ', 'k',o['k'],'n',o['nterms'],'r1 %+.3f'%o['res'][0][0],'r2 %+.3f'%o['res'][1][0],'r3 %+.3f'%o['res'][2][0], 'eo %+.2f'%o['eo'], 'pw1 %+.3f'%o['res'][0][1],'rw %+.3f'%o['rw'], 't2 %.1f'%o['res'][1][2],'t3 %.2f'%o['res'][2][2])
