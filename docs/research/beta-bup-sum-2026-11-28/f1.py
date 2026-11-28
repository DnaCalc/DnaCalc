"""Unit-ratio rows: needed perturbation interval of the last unrounded value, by binade of S, p, s18, u18."""
import json, math
from collections import Counter, defaultdict
from infer import *
S6=json.load(open(W+"e6-S.json"))
rows=[]
for xh,sc in S6.items():
    if len(sc)!=1: continue
    xx=F(xh); target=F(sc[0])
    s=Fr(1); hist=[]
    for k in range(18):
        p=xx*s; u=S(X(p)); e=1+u; s2=S(X(e)); hist.append((p,u,e,s2)); s=s2
    pre=1+xx*s
    ulp=Fr(2)**(math.frexp(float(target))[1]-53)
    # delta interval so that RN53(pre+delta)=target  (ignoring ties)
    lo=(target-ulp/2-pre); hi=(target+ulp/2-pre)
    rows.append((xh,float(xx),float(target),float(s),float(hist[-1][1]),float(lo*2**53),float(hi*2**53),float(ulp*2**53)))
json.dump(rows,open(W+"f1.json","w"))
# stats: needed |delta| lower bounds (flip rows) in units of 2^-53
fl=[r for r in rows if not (r[5]<=0<=r[6])]
print("rows",len(rows),"flips",len(fl))
def need(r): return r[5] if r[5]>0 else r[6]
for nm,sel in (("S<4",lambda r:r[2]<4),("S in[4,8)",lambda r:4<=r[2]<8),("S>=8",lambda r:r[2]>=8)):
    sub=[r for r in fl if sel(r)]; allr=[r for r in rows if sel(r)]
    if not sub: continue
    nd=sorted(abs(need(r)) for r in sub)
    print(nm,"n",len(allr),"flips",len(sub),"max need %.3f  q90 %.3f median %.3f (x 2^-53)"%(nd[-1],nd[int(len(nd)*.9)],nd[len(nd)//2]))
    print("   signs",Counter(1 if need(r)>0 else -1 for r in sub))
# for non-flip rows: the tightest bounds on delta: how many rows constrain |delta|< t
for nm,sel in (("S<4",lambda r:r[2]<4),("S in[4,8)",lambda r:4<=r[2]<8)):
    sub=[r for r in rows if sel(r) and (r[5]<=0<=r[6])]
    for t in (0.1,0.2,0.3,0.5,0.75,1.0):
        nn=sum(1 for r in sub if min(-r[5],r[6])<t)
        ff=sum(1 for r in fl if sel(r) and abs(need(r))<t)
        print("  %s margin<%.2f: nonflip %d flip %d"%(nm,t,nn,ff))
