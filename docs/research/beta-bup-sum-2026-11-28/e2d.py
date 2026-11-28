import json, math, statistics as S_
from collections import defaultdict
from lbt import *
rows=json.load(open(W+"e2-S.json"))
g=defaultdict(list)
for ah,bh,xh,sc,e in rows:
    if sc: g[(xh,bh)].append((f(ah),(e[0]+e[1])/2,len(sc)))
for k in sorted(g):
    v=sorted(g[k])
    e=[r[1] for r in v]
    print("x",f(k[0]),"b",f(k[1]),"n",len(e),"mean %.3f sd %.3f min %.2f max %.2f"%(S_.mean(e),S_.pstdev(e),min(e),max(e)))
    # by a ranges
    for lo,hi in [(1,3),(3,6),(6,9),(9,12),(12,15.01)]:
        s=[r[1] for r in v if lo<=r[0]<hi]
        print("    a in [%g,%g): n %d mean %+.3f sd %.3f"%(lo,hi,len(s),S_.mean(s),S_.pstdev(s)))
