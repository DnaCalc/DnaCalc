import json, statistics as S_
from collections import defaultdict
from infer import *
res=json.load(open(W+"e3.json"))
g=defaultdict(list)
for ah,bh,xh,sc in res:
    if not sc: g[(f(ah),"unreach")].append(1); continue
    lo1,hi1=err_ulp(sc,ah,bh,xh)          # vs true b
    lo2,hi2=err_ulp(sc,ah,b(1.0),xh)      # vs unit ratio
    z=f(xh)
    zb=min(int((z-0.70)/0.05),4)
    g[(f(ah),zb)].append(((lo1+hi1)/2,(lo2+hi2)/2,len(sc)))
for k in sorted(g,key=str):
    v=g[k]
    if k[1]=="unreach": print(k,len(v)); continue
    print("a %5.2f zbin %.2f n %3d  vs true-b: mean %+.3f sd %.3f | vs unit: mean %+.3f sd %.3f"%(k[0],0.70+0.05*k[1],len(v),S_.mean(r[0] for r in v),S_.pstdev(r[0] for r in v),S_.mean(r[1] for r in v),S_.pstdev(r[1] for r in v)))
