import random, json, math
from collections import Counter
from infer import *
random.seed(606)
bb=f("3fefffffffffffff")
xs=[random.uniform(0.70,0.90) for _ in range(3000)]
cases=[(a,bb,x) for x in xs for a in (7.25,12.5)]
one=b(1.0); zero=b(0.0)
T=ask("BETA.DIST",[(b(x),b(a),b(bb_),one) for a,bb_,x in cases])
P=ask("BETA.DIST",[(b(x),b(a+20),b(bb_),one) for a,bb_,x in cases])
D=ask("BETA.DIST",[(b(x),b(a),b(bb_),zero) for a,bb_,x in cases])
st=Counter(); tot=Counter()
for (a,bb_,x),t,p,d in zip(cases,T,P,D):
    fi=F(first_of(b(a),b(x),d)); pp=F(p)
    xx=Fr(x); s=Fr(1); u=None
    for k in range(19):
        u=S(X(xx*s)); s=S(X(1+u))
    tie=(1+u)!=s
    preds={
     "G1":S(X(S(X(fi*s))+pp)),
     "G2":S(X(S(X(fi+S(X(fi*u))))+pp)),
     "G3":S(X(S(X(fi*u))+S(X(fi+pp)))),
     "G4":S(X(S(X(S(X(fi*u))+pp))+fi)),
     "G5":S(X(X(fi*s)+pp)),
     "G6":S(X(X(fi*X(1+u))+pp)),
     "G7":S(X(S(X(fi*X(1+u)))+pp)),
     "G8":S(X(X(fi+X(fi*u))+pp)),
     "G9":S(X(S(X(fi+X(fi*u)))+pp)),
    }
    zone="tie" if tie else "notie"
    tot[zone]+=1
    for k,v in preds.items():
        if H(v)==t: st[(zone,k)]+=1
for z in ("notie","tie"):
    print(z,tot[z],{k[1]:v for k,v in sorted(st.items()) if k[0]==z})
