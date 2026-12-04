import json,collections,struct,sys
import numpy as np
from fractions import Fraction as Fr
def f(h): return struct.unpack('>d',bytes.fromhex(h))[0]
def bits(x): return struct.unpack('>Q',struct.pack('>d',x))[0]
def ulp(x):
    b=bits(abs(float(x))); return Fr(struct.unpack('>d',struct.pack('>Q',b+1))[0])-Fr(abs(float(x)))
def rn(fr,prec=53):
    if fr==0: return Fr(0)
    s=1 if fr>0 else -1; a=abs(fr)
    e=a.numerator.bit_length()-a.denominator.bit_length()
    if Fr(2)**e>a: e-=1
    q=Fr(2)**(e-prec+1); n=a/q; fl=n.numerator//n.denominator; r=n-fl
    if r>Fr(1,2) or (r==Fr(1,2) and fl&1): fl+=1
    return s*fl*q
def st(fr): return rn(rn(fr,64),53)
rows=json.load(open('rows_m.json'))
X=[];Y=[];names=['r1','rw_t','rv_t','rq_t','r2','mant_t']
for x in rows:
    if not (x['m']==0 and x['even_hi']): continue
    if x['k']>10: continue
    u=abs(Fr(f(x['u']))); us=-u; qx=2+us; q=st(qx); vx=u/q; v=st(rn(vx,64)); w=st(v*v)
    pe=rn(v*w,64); t1x=pe/3; t1=st(rn(t1x,64)); U=ulp(t1)
    r1=(t1-t1x)/U
    rw_t=(w-v*v)/(v*v)*t1/U       # effect of w rounding on term1 in ulps (positive: stored w too big)
    rv_t=(v-vx)/vx*t1/U           # per power of v
    rq_t=(q-qx)/qx*t1/U
    pw=st(pe); pe2=rn(pw*w,64); ex=t1+rn(pe2/5,64); t2=st(ex); r2=(t2-ex)/ulp(t2)
    mant=float(t1/ (Fr(2)**(t1.numerator.bit_length()-t1.denominator.bit_length())))
    X.append([float(r1),float(rw_t),float(rv_t),float(rq_t),float(r2),mant]); Y.append(0 if x['hi'] else 1)
X=np.array(X);Y=np.array(Y)
print(len(Y),Y.sum())
A=np.c_[X,np.ones(len(Y))]
c,_,_,_=np.linalg.lstsq(A,Y,rcond=None)
for n,cc in zip(names+['const'],c): print(n,'%.3f'%cc)
for i,n in enumerate(names): print(n,'corr %.3f'%np.corrcoef(X[:,i],Y)[0,1])
np.save('X.npy',X);np.save('Y.npy',Y)
