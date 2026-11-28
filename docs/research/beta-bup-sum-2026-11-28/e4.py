import random, json, statistics as S_
from infer import *
random.seed(404)
cases=[];meta=[]
for bits in [6,10,14,18,22,26,30,36,44,53]:
    for _ in range(120):
        x=random.uniform(0.86,0.89)
        if bits<53:
            q=2.0**bits; x=round(x*q)/q
        cases.append((12.5,0.5,x)); meta.append(bits)
res=collect(cases)
json.dump([r+(m,) for r,m in zip(res,meta)],open(W+"e4.json","w"))
from collections import defaultdict
g=defaultdict(list)
for (ah,bh,xh,sc),m in zip(res,meta):
    if not sc: g[m].append(None); continue
    lo,hi=err_ulp(sc,ah,bh,xh); g[m].append((lo+hi)/2)
for m in sorted(g):
    v=[e for e in g[m] if e is not None]
    print("bits %2d n %3d unreach %d mean %+.3f sd %.3f"%(m,len(v),len(g[m])-len(v),S_.mean(v),S_.pstdev(v)))
