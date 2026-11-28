import json
from collections import defaultdict
from infer import *
from sv import run_variants
res=json.load(open(W+"e3.json"))
cases=[];cands=[]
for ah,bh,xh,sc in res:
    if f(xh)<0.9 and sc:
        cases.append((ah,bh,xh)); cands.append(set(sc))
names,M=run_variants(cases,"sv3")
tot=defaultdict(int)
for row,c in zip(M,cands):
    for nm,v in zip(names,row):
        if v in c: tot[nm]+=1
res=sorted(((tot[nm],nm) for nm in names),reverse=True)
print(len(cases))
seen=set()
for r in res:
    if r[0] in seen: continue
    seen.add(r[0]); print(r, [nm for t,nm in res if t==r[0]][:8])
    if len(seen)>12: break
