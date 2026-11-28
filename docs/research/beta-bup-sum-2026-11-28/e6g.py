import random, json, math
from collections import Counter, defaultdict
from infer import *
random.seed(606)
bb=f("3fefffffffffffff")
xs=[random.uniform(0.70,0.90) for _ in range(3000)]
cases=[(a,bb,x) for x in xs for a in (7.25,12.5)]
one=b(1.0); zero=b(0.0)
T=ask("BETA.DIST",[(b(x),b(a),b(bb_),one) for a,bb_,x in cases])
P=ask("BETA.DIST",[(b(x),b(a+20),b(bb_),one) for a,bb_,x in cases])
D=ask("BETA.DIST",[(b(x),b(a),b(bb_),zero) for a,bb_,x in cases])
byx=defaultdict(dict)
for (a,bb_,x),t,p,d in zip(cases,T,P,D):
    fi=F(first_of(b(a),b(x),d)); pp=F(p); xx=Fr(x)
    s=Fr(1)
    for k in range(18): s=S(X(1+S(X(xx*s))))
    s=S(X(1+X(xx*s)))
    ok = H(S(X(S(X(fi*s))+pp)))==t
    byx[x][a]=(ok, float(s), float(pp/F(t)))
c=Counter((v[7.25][0],v[12.5][0]) for v in byx.values())
print("(ok@7.25, ok@12.5):",c)
# misses vs z
zb=defaultdict(lambda:[0,0,0])
for x,v in byx.items():
    k=int(x*50)/50
    zb[k][0]+=1
    if not v[7.25][0]: zb[k][1]+=1
    if not v[12.5][0]: zb[k][2]+=1
for k in sorted(zb): print("z %.2f n %d miss7.25 %d miss12.5 %d"%(k,*zb[k]))
