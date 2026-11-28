"""Horner step forms under skeleton A on ladder-type rows (E8, E12), unit rows (E6) and E1."""
import json, math, sys
from collections import Counter
from infer import *
from g1 import st
def coefs(a,bb):
    apb=st(a+bb); ap1=st(a+1); c=Fr(1); C=[c]
    for k in range(19):
        c=st(c*st(st(apb+k)/st(ap1+k))); C.append(c)
    return C
def ev(C,x,step,last):
    s=C[18]
    for m in range(17,-1,-1):
        if step=="st(c+st(x*s))": s=st(C[m]+st(x*s))
        elif step=="st(c+X(x*s))": s=st(C[m]+X(x*s))
        elif step=="st(st(x*s)+c) [same]": s=st(st(x*s)+C[m])
        elif step=="st(c+st(s*x)) m>0, last reg": s=st(C[m]+(st(x*s) if m>0 else X(x*s)))
    p=x**19
    if last=="X(c19*x^19)": t=X(C[19]*p)
    elif last=="st(c19*st(x^19))": t=st(C[19]*st(p))
    elif last=="st(c19*x^19)": t=st(C[19]*p)
    elif last=="X(c19*st(x^19))": t=X(C[19]*st(p))
    return st(s+t)
STEPS=["st(c+st(x*s))","st(c+X(x*s))","st(c+st(s*x)) m>0, last reg"]
LASTS=["X(c19*x^19)","st(c19*st(x^19))","st(c19*x^19)","X(c19*st(x^19))"]
def score(rows,label):
    res=Counter(); n=0
    for a,bb,x,sc in rows:
        if not sc: continue
        n+=1; C=coefs(a,bb)
        for stp in STEPS:
            for la in LASTS:
                if H(ev(C,x,stp,la)) in sc: res[(stp,la)]+=1
    print("==",label,"rows",n)
    for k,v in res.most_common(): print("   %-30s %-20s %d"%(k+(v,)))
if __name__=="__main__":
    d8=json.load(open(W+"e8.json")); d12=json.load(open(W+"e12.json"))
    score([(F(r[0][0]),F(r[0][1]),F(r[0][2]),r[0][3]) for r in d8 if r[1]<=50],"E8 ladder j<=50")
    score([(F(r[0][0]),F(r[0][1]),F(r[0][2]),r[0][3]) for r in d12],"E12")
    S6=json.load(open(W+"e6-S.json"))
    score([(Fr(29,4),F("3fefffffffffffff"),F(xh),sc) for xh,sc in list(S6.items())[:800] if len(sc)==1],"E6 unit (800)")
    e1=json.load(open(W+"e1-S.json"))[:600]
    score([(Fr(25,2),Fr(1,2),F(z),sc) for z,sc,_ in e1],"E1 (600)")
