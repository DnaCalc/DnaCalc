import json, math
from collections import Counter
from infer import *
S6=json.load(open(W+"e6-S.json"))
rows=[]
for xh,sc in S6.items():
    if len(sc)!=1: continue
    xx=F(xh); target=F(sc[0])
    s=Fr(1); resid_p=[]; resid_s=[]; ss=[s]
    for k in range(18):
        p=xx*s; u=S(X(p)); e=1+u; s2=S(X(e))
        resid_p.append(p-u); resid_s.append(e-s2); s=s2; ss.append(s)
    pre=1+xx*s; Sm=S(X(1+X(xx*s)))
    ulp=Fr(2)**(math.frexp(float(Sm))[1]-53)
    frac=(pre-Sm)/ulp
    if abs(frac)<Fr(2,5): continue
    d=int((target-Sm)/ulp)
    if d not in (0,1,-1): continue
    sg=1 if frac>0 else -1
    flip = (d==sg)
    margin=Fr(1,2)-abs(frac)
    # candidate perturbations in ulp(S), signed along frac
    cands={}
    for j in range(1,7):            # residual of product at step 18-j+1 .. propagated
        k=18-j
        cands["prodres@%d"%(k+1)]=sg*resid_p[k]*xx**j/ulp
        cands["sumres@%d"%(k+1)]=sg*resid_s[k]*xx**j/ulp
    rows.append((flip,float(margin),{k:float(v) for k,v in cands.items()}))
print("rows with |frac|>0.4:",len(rows),"flips:",sum(r[0] for r in rows))
names=list(rows[0][2])
for nm in names:
    for scale in (1,0.5,0.25):
        ok=sum(1 for fl,m,c in rows if ((c[nm]*scale>m)==fl))
        print("%-12s x%-4s predicts %d / %d"%(nm,scale,ok,len(rows)))
base=sum(1 for fl,m,c in rows if not fl); print("baseline (never flip):",base)
