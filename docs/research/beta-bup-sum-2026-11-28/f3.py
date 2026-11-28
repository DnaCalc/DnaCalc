import json, math
from collections import Counter, defaultdict
rows=json.load(open("f1.json"))
# row: xh, x, S, s18, u18, lo, hi, ulp   (units 2^-53)
def need(r): return r[5] if r[5]>0 else r[6]
bins=[(3.1,3.3),(3.3,3.6),(3.6,4),(4,4.3),(4.3,5),(5,6),(6,8),(8,16)]
for lo,hi in bins:
    sub=[r for r in rows if lo<=r[2]<hi]
    fl=[r for r in sub if not (r[5]<=0<=r[6])]
    nd=sorted(abs(need(r)) for r in fl)
    # flip rate by margin class
    def rate(t0,t1):
        f=sum(1 for r in fl if t0<=abs(need(r))<t1)
        n=sum(1 for r in sub if (r[5]<=0<=r[6]) and t0<=min(-r[5],r[6])<t1)
        return "%d/%d"%(f,f+n)
    if not sub: continue
    xs=[r[1] for r in sub]; ss=[r[3] for r in sub]
    print("S[%.1f,%.1f) n %4d x %.3f-%.3f s18 %.2f-%.2f flips %3d max %.2f | m<.25 %s .25-.5 %s .5-1 %s 1-1.5 %s 1.5-2.5 %s"%(lo,hi,len(sub),min(xs),max(xs),min(ss),max(ss),len(fl),nd[-1] if nd else 0,rate(0,.25),rate(.25,.5),rate(.5,1),rate(1,1.5),rate(1.5,2.5)))
