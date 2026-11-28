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
st=Counter()
for (a,bb_,x),t,p,d in zip(cases,T,P,D):
    fi=F(first_of(b(a),b(x),d)); pp=F(p); xx=Fr(x)
    s=Fr(1)
    for k in range(18): s=S(X(1+S(X(xx*s))))
    s18=s
    u=S(X(xx*s18))
    pr={
     "K1":S(X(S(X(fi*S(X(1+X(xx*s18)))))+pp)),
     "K2":S(X(S(X(fi*X(1+X(xx*s18))))+pp)),
     "K3":S(X(S(X(fi+S(X(fi*u))))+pp)),
     "K4":S(X(S(X(fi+X(X(fi*xx)*s18)))+pp)),
     "K5":S(X(S(X(fi+S(X(S(X(fi*xx))*s18))))+pp)),
     "K6":S(X(S(X(fi+X(fi*X(xx*s18))))+pp)),
     "K7":S(X(X(fi*X(1+X(xx*s18)))+pp)),
     "K8":S(X(S(X(S(X(fi*xx))*s18))+S(X(fi+pp)))),
     "K9":S(X(S(X(fi*S(X(1+u))))+pp)),
    }
    for k,v in pr.items():
        if H(v)==t: st[k]+=1
print(sorted(st.items()))
