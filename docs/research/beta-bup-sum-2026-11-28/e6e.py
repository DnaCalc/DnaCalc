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
st=Counter(); ex=[]
for (a,bb_,x),t,p,d in zip(cases,T,P,D):
    fi=first_of(b(a),b(x),d)
    sc=scands(fi,wc(t,p))
    xx=Fr(x); s=Fr(1); u=None; sprev=None
    for k in range(19):
        sprev=s; u=S(X(xx*s)); s=S(X(1+u))
    if (1+u)==s: continue
    ulp=Fr(2)**(math.frexp(float(s))[1]-53)
    lo=(1+u)-ulp/2; hi=(1+u)+ulp/2
    even=s; odd=lo if even==hi else hi
    key=("E" if H(even) in sc else "-")+("O" if H(odd) in sc else "-")
    # where is the exact product x*sprev relative to u (the stored product)?
    exact_t=xx*sprev
    side = "t_exact>u" if exact_t>u else ("t_exact<u" if exact_t<u else "eq")
    oddside = "odd_above" if odd>even else "odd_below"
    st[(key,side,oddside)]+=1
for k in sorted(st): print(k,st[k])
