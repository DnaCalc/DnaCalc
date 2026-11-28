"""Numerator/denominator/coefficient generation variants under skeleton A, on E2 non-unit rows (random a, dyadic x)."""
import json, math, sys, itertools
from collections import Counter, defaultdict
from infer import *
from g1 import st
def nums(a,bb,kind):
    out=[]
    if kind=="st(st(a+b)+k)":
        apb=st(a+bb); out=[st(apb+k) for k in range(19)]
    elif kind=="st(st(a+k)+b)":
        out=[st(st(a+k)+bb) for k in range(19)]
    elif kind=="run+1":
        v=st(a+bb)
        for k in range(19): out.append(v); v=st(v+1)
    elif kind=="st(a+b+k)":
        out=[st(a+bb+k) for k in range(19)]
    elif kind=="st(a+st(b+k))":
        out=[st(a+st(bb+k)) for k in range(19)]
    elif kind=="st(st(a+k+1)+(b-1))":
        out=[st(st(a+k+1)+st(bb-1)) for k in range(19)]
    return out
def dens(a,kind):
    out=[]
    if kind=="st(st(a+1)+k)":
        ap1=st(a+1); out=[st(ap1+k) for k in range(19)]
    elif kind=="st(a+(k+1))":
        out=[st(a+k+1) for k in range(19)]
    elif kind=="st(st(a+k)+1)":
        out=[st(st(a+k)+1) for k in range(19)]
    elif kind=="run+1":
        v=st(a+1)
        for k in range(19): out.append(v); v=st(v+1)
    return out
def coefs(N,D,kind):
    c=Fr(1); out=[c]
    for num,den in zip(N,D):
        if kind=="c*st(n/d)": c=st(c*st(num/den))
        elif kind=="st(c*n)/d": c=st(st(c*num)/den)
        elif kind=="st(c/d)*n": c=st(st(c/den)*num)
        elif kind=="c*(n/d)reg": c=st(c*X(num/den))
        elif kind=="(c*n/d)reg": c=st(X(c*num)/den)
        out.append(c)
    return out
def evalA(C,x):
    s=C[18]
    for m in range(17,-1,-1): s=st(C[m]+st(x*s))
    return st(s+C[19]*x**19)
NK=["st(st(a+b)+k)","st(st(a+k)+b)","run+1","st(a+b+k)","st(a+st(b+k))","st(st(a+k+1)+(b-1))"]
DK=["st(st(a+1)+k)","st(a+(k+1))","st(st(a+k)+1)","run+1"]
CK=["c*st(n/d)","st(c*n)/d","st(c/d)*n","c*(n/d)reg","(c*n/d)reg"]
if __name__=="__main__":
    d=json.load(open(W+"e2-S.json"))
    rows=[(F(r[0]),F(r[1]),F(r[2]),r[3]) for r in d if r[1]!="3fefffffffffffff" and r[3]]
    res=Counter()
    for a,bb,x,sc in rows:
        NN={k:nums(a,bb,k) for k in NK}; DD={k:dens(a,k) for k in DK}
        seen={}
        for nk,dk,ck in itertools.product(NK,DK,CK):
            C=coefs(NN[nk],DD[dk],ck); key=tuple(C)
            if key not in seen: seen[key]=H(evalA(C,x)) in sc
            if seen[key]: res[(nk,dk,ck)]+=1
    print("rows",len(rows))
    for k,v in res.most_common(25): print("  %-22s %-16s %-12s %d"%(k+(v,)))
    print("  ...")
    for k,v in res.most_common()[-5:]: print("  %-22s %-16s %-12s %d"%(k+(v,)))
