import json, math
from lbt import *
rows=json.load(open(W+"e2-S.json"))
for xh in [b(0.75),b(0.875)]:
    print("x",f(xh),"b=0.5, quarter-grid a: (a, err lo..hi in ulp, ncand)")
    out=[]
    for ah,bh,xh2,sc,e in rows:
        a=f(ah)
        if bh==b(0.5) and xh2==xh and a*4==int(a*4) and sc:
            out.append("%g:%+.2f..%+.2f"%(a,e[0],e[1]))
    print("  ".join(out))
