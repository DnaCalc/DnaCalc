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
def traj(xx, nA, mode):
    """nA steps of A-type then remaining steps (19-nA) of E-type (ext product)."""
    s=Fr(1)
    for k in range(19):
        if k<nA: s=S(X(1+S(X(xx*s))))
        else: s=S(X(1+X(xx*s)))
    return s
st=Counter(); n=0
for (a,bb_,x),t,p,d in zip(cases,T,P,D):
    fi=F(first_of(b(a),b(x),d)); pp=F(p); xx=Fr(x); n+=1
    for nA in (19,18,17,16,10,0):
        s=traj(xx,nA,None)
        if H(S(X(S(X(fi*s))+pp)))==t: st[nA]+=1
print(n,sorted(st.items()))
