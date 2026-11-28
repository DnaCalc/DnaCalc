import json, math
from collections import Counter, defaultdict
from infer import *
S6=json.load(open(W+"e6-S.json"))
def stepA(xx,s): return S(X(1+S(X(xx*s))))
def stepE(xx,s): return S(X(1+X(xx*s)))
zc=defaultdict(lambda:[0,0]); dc=Counter(); rows=[]
for xh,sc in list(S6.items()):
    if len(sc)!=1: continue
    xx=F(xh); target=F(sc[0])
    states={Fr(1)}
    for k in range(19):
        states={f_(xx,s) for s in states for f_ in (stepA,stepE)}
    s=Fr(1)
    for k in range(18): s=stepA(xx,s)
    Sm=stepE(xx,s)
    ulp=Fr(2)**(math.frexp(float(Sm))[1]-53)
    z=float(xx); zb=int(z*50)/50
    zc[zb][0]+=1
    if target not in states:
        zc[zb][1]+=1; dc[int((target-Sm)/ulp)]+=1
        rows.append((z,float(Sm),int((target-Sm)/ulp),float((1+xx*s-Sm)/ulp)))
print("unsolved by z:",[(k,v[1],v[0]) for k,v in sorted(zc.items())])
print("d dist:",sorted(dc.items()))
for r in rows[:30]: print("z %.6f S %.4f d %+d frac %+.3f"%r)
