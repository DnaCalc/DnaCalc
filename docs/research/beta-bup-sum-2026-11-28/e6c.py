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
st=Counter()
for (a,bb_,x),t,p,d in zip(cases,T,P,D):
    fi=F(first_of(b(a),b(x),d)); wset=set(wc(t,p))
    xx=Fr(x)
    # A: all stored
    s=Fr(1)
    for k in range(19): s=S(X(1+S(X(xx*s))))
    wA=H(X(fi*s))
    # B2: u stored, 1+u in register
    se=Fr(1)
    for k in range(19):
        u=S(X(xx*se)); se=X(1+u)
    wB=H(X(fi*se))
    # B3: like B2 but the final sum stored before the product
    wB3=H(X(fi*S(se)))
    zone="S<4" if s<4 else ("4-5" if s<5 else ("5-8" if s<8 else "8+"))
    st[(zone,"A" if wA in wset else "-","B2" if wB in wset else "-","B3" if wB3 in wset else "-")]+=1
for k in sorted(st): print(k,st[k])
tot=sum(st.values())
print("A",sum(v for k,v in st.items() if k[1]=="A"),"B2",sum(v for k,v in st.items() if k[2]=="B2"),"B3",sum(v for k,v in st.items() if k[3]=="B3"),"of",tot)
