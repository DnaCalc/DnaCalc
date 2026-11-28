import json, math
from collections import Counter
from lbt import *
d=json.load(open(W+"e1.json"))
zs=d["zs"];T=d["T"];P=d["P"];ours=d["ours"]
def nxt(h,k): return "%016x"%(int(h,16)+k)
def add_st(wh,ph): return H(X(F(wh)+F(ph)))
cnt=Counter(); offs=Counter(); rows=[]
for i,(z,t,p,o) in enumerate(zip(zs,T,P,ours)):
    w_ours=o[5]; tot_ours=o[8]
    # candidate w: doubles around T-P
    q=F(t)-F(p)
    w0=H(q)
    cands=[nxt(w0,k) for k in range(-6,7) if add_st(nxt(w0,k),p)==t]
    if not cands: cnt["nocand"]+=1; continue
    lo=min(int(c,16) for c in cands); hi=max(int(c,16) for c in cands)
    wi=int(w_ours,16)
    off=0 if lo<=wi<=hi else (wi-lo if wi<lo else wi-hi)
    offs[off]+=1
    cnt[("Tmatch" if t==tot_ours else "Tmiss", "w_in" if off==0 else "w_out", len(cands))]+=1
    rows.append((f(z),off,len(cands),ulps(tot_ours,t)))
print(sorted(cnt.items(),key=str))
print("w offset (ours - excel interval) dist:",sorted(offs.items()))
json.dump(rows,open(W+"e1a.json","w"))
# exponent relation
import statistics
ex=[(math.frexp(f(o[5]))[1],math.frexp(f(t))[1],math.frexp(f(p))[1]) for t,p,o in zip(T,P,ours)]
print(Counter(ex).most_common(8))
