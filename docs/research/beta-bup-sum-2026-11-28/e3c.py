import json
from collections import Counter
from infer import *
res=json.load(open(W+"e3.json"))
def horner(x,n=20,st_mid=True):
    s=Fr(1)
    for k in range(n-1):
        t=X(x*s)
        if st_mid: t=S(t)
        s=S(X(1+t))
    return H(s)
offs=Counter();bya=Counter();byz=Counter();ex=[]
for ah,bh,xh,sc in res:
    z=f(xh)
    if z>=0.9 or not sc: continue
    v=horner(F(xh))
    lo=min(int(c,16) for c in sc);hi=max(int(c,16) for c in sc);vi=int(v,16)
    off=0 if lo<=vi<=hi else (vi-lo if vi<lo else vi-hi)
    offs[off]+=1
    if off: bya[f(ah)]+=1; byz[int(z*20)/20]+=1; ex.append((ah,xh,v,sc,off))
print("offsets",sorted(offs.items()));print("by a",bya);print("by z",sorted(byz.items()))
for e in ex[:12]: print(e)
