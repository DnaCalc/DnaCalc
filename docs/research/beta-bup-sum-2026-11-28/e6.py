import random, json, math
from collections import Counter, defaultdict
from infer import *
random.seed(606)
bb=f("3fefffffffffffff")
xs=[random.uniform(0.70,0.90) for _ in range(3000)]
res=collect([(a,bb,x) for x in xs for a in (7.25,12.5)])
byx=defaultdict(list)
for ah,bh,xh,sc in res: byx[xh].append(set(sc))
S6={xh:sorted(set.intersection(*v)) for xh,v in byx.items()}
json.dump(S6,open(W+"e6-S.json","w"))
print(Counter(len(v) for v in S6.values()))
def horner(x,n=20):
    s=Fr(1)
    for k in range(n-1): s=S(X(1+S(X(x*s))))
    return s
bins=defaultdict(lambda:[0,0])
for xh,sc in S6.items():
    if len(sc)!=1: continue
    x=F(xh); h=horner(x); Sv=float(h)
    k=round(Sv*10)/10 if Sv<6 else round(Sv*2)/2
    bins[k][0]+=1
    if H(h)!=sc[0]: bins[k][1]+=1
for k in sorted(bins): print("S~%.2f n %3d miss %3d  %.2f"%(k,bins[k][0],bins[k][1],bins[k][1]/bins[k][0]))
