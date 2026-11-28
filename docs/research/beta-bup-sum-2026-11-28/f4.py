"""Sign agreement and one-coefficient fits of the needed last-value perturbation against step residuals."""
import json, math
from collections import Counter, defaultdict
from infer import *
S6=json.load(open(W+"e6-S.json"))
U=Fr(2)**-53
rows=[]
for xh,sc in S6.items():
    if len(sc)!=1: continue
    xx=F(xh); target=F(sc[0])
    s=Fr(1); q={}
    for k in range(1,19):
        p=xx*s; u=S(X(p)); e=1+u; s2=S(X(e))
        q["rho%d"%k]=(p-u)/U; q["sig%d"%k]=(e-s2)/U; q["tot%d"%k]=(1+p-s2)/U
        s=s2
    p=xx*s; pre=1+p
    q["rho19"]=(p-S(X(p)))/U
    q["sig19"]=(1+S(X(p))-S(X(1+S(X(p)))))/U
    ulp=Fr(2)**(math.frexp(float(target))[1]-53)
    lo=(target-ulp/2-pre)/U; hi=(target+ulp/2-pre)/U
    rows.append((float(xx),float(target),float(lo),float(hi),{k:float(v) for k,v in q.items()}))
json.dump(rows,open(W+"f4.json","w"))
fl=[r for r in rows if not (r[2]<=0<=r[3])]
print("rows",len(rows),"flips",len(fl))
names=list(rows[0][4])
for nm in names:
    agree=sum(1 for r in fl if r[4][nm]!=0 and ((r[2]>0)==(r[4][nm]>0)))
    nz=sum(1 for r in fl if r[4][nm]!=0)
    # best single coefficient c: delta = c * q * x^(19-k)
    k=int(nm[3:]); 
    best=(0,0)
    for ci in range(-80,81):
        c=ci/40
        ok=0
        for r in rows:
            d=c*r[4][nm]*r[0]**(19-k)
            if r[2]<d<r[3]: ok+=1
        if ok>best[0]: best=(ok,c)
    print("%-6s sign agree %3d/%3d   best c %+.3f ok %d/%d (c=0: %d)"%(nm,agree,nz,best[1],best[0],len(rows),len(rows)-len(fl)))
