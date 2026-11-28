import random, json, statistics as S_
from collections import Counter
from infer import *
random.seed(303)
bb=f("3fefffffffffffff")
xs=[random.uniform(0.70,0.96) for _ in range(500)]
avs=[2.5,7.25,12.5]
cases=[(a,bb,x) for x in xs for a in avs]
res=collect(cases)
json.dump(res,open(W+"e3.json","w"))
byx={}
for ah,bh,xh,sc in res:
    byx.setdefault(xh,[]).append(set(sc))
S3={}
cnt=Counter()
for xh,sets in byx.items():
    inter=set.intersection(*sets)
    cnt[len(inter)]+=1
    S3[xh]=sorted(inter)
print("intersection sizes",cnt)
json.dump(S3,open(W+"e3-S.json","w"))
errs=[]
for xh,sc in S3.items():
    if len(sc)==1:
        lo,hi=err_ulp(sc,b(2.0),b(1.0),xh)
        errs.append((f(xh),lo))
print("unique",len(errs),"mean err %.3f sd %.3f min %.2f max %.2f"%(S_.mean(e[1] for e in errs),S_.pstdev(e[1] for e in errs),min(e[1] for e in errs),max(e[1] for e in errs)))
for lo in [0.70,0.75,0.80,0.85,0.90]:
    s=[e[1] for e in errs if lo<=e[0]<lo+0.05 or (lo==0.90 and e[0]>=0.9)]
    print(lo,len(s),"mean %+.3f sd %.3f"%(S_.mean(s),S_.pstdev(s)))
