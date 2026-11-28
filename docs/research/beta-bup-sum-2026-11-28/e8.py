import json, math, itertools
from collections import Counter, defaultdict
from infer import *
avals=[1.5,2.0,2.5,3.0,3.5,4.25,5.0,6.0,7.25,8.5,10.0,12.5,14.0]
js=[53,52,51,50,49,48,47,46,45,44,42,40,36,30,20,10,3,2,1]
x=0.75
cases=[(a,1.0-2.0**-j,x) for j in js for a in avals]
res=collect(cases)
json.dump([(r,j) for r,(j,a) in zip(res,[(j,a) for j in js for a in avals])],open(W+"e8.json","w"))
def prog(a,bb,x,quot,order,last_unrounded=True,n=20):
    """nested: s = 1 + r_k*x*s, binary64 ops; quot: 'st' stored quotient, 'ext' register quotient, 'nd' num*..../den"""
    apb=S(X(a+bb)); ap1=S(X(a+1)); s=Fr(1)
    for k in range(n-2,-1,-1):
        last=(k==0) and last_unrounded
        num=S(X(apb+k)); den=S(X(ap1+k))
        st=(lambda q:X(q)) if last else (lambda q:S(X(q)))
        if quot=="nd":
            if order==0: t=st(X(st(st(num*x)*s))/den) if False else st(S(X(S(X(num*x))*s))/den) if not last else X(X(X(num*x)*s)/den)
            elif order==1: t=st(S(X(num*S(X(x*s))))/den) if not last else X(X(num*X(x*s))/den)
            else: t=st(num*S(X(S(X(x*s))/den))) if not last else X(num*X(X(x*s)/den))
        else:
            r=X(num/den)
            if quot=="st": r=S(r)
            if order==0: t=st(r*st(x*s))
            elif order==1: t=st(st(r*x)*s)
            else: t=st(st(r*s)*x)
        s=S(X(1+t))
    return H(s)
hyp=[(q,o,l) for q in ("st","ext","nd") for o in (0,1,2) for l in (True,False)]
score=Counter(); byj=defaultdict(Counter); n=0
rows=[]
for (ah,bh,xh,sc),(j,a) in zip(res,[(j,a) for j in js for a in avals]):
    if not sc: continue
    n+=1
    for h in hyp:
        v=prog(F(ah),F(bh),F(xh),*h)
        if v in sc: score[h]+=1; byj[j][h]+=1
print("cases with candidates",n)
for h,v in score.most_common(): print(h,v, " by j:",[byj[j][h] for j in js])
