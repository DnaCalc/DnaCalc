"""num = (apb + i) - 1, den = (ap1 + i) - 1 with i = k+1 (the C reading of apb + i - 1)."""
import json, math, sys, itertools
from collections import Counter
from infer import *
from g1 import st
from g3 import evalA
def coefs(a,bb,nk,dk):
    apb=st(a+bb); ap1=st(a+1); c=Fr(1); C=[c]
    for k in range(19):
        i=k+1
        num=st(st(apb+i)-1) if nk=="(apb+i)-1" else st(apb+k)
        den=st(st(ap1+i)-1) if dk=="(ap1+i)-1" else st(ap1+k)
        c=st(c*st(num/den)); C.append(c)
    return C
def score(rows,label):
    res=Counter(); n=0
    for a,bb,x,sc in rows:
        if not sc: continue
        n+=1
        for nk,dk in itertools.product(("apb+l","(apb+i)-1"),("ap1+l","(ap1+i)-1")):
            if H(evalA(coefs(a,bb,nk,dk),x)) in sc: res[(nk,dk)]+=1
    print("==",label,"rows",n," ".join("%s/%s: %d;"%(k[0],k[1],v) for k,v in res.most_common()))
d2=json.load(open(W+"e2-S.json")); d8=json.load(open(W+"e8.json")); d12=json.load(open(W+"e12.json")); d14=json.load(open(W+"e14.json"))
score([(F(r[0]),F(r[1]),F(r[2]),r[3]) for r in d2 if r[1]!="3fefffffffffffff"],"E2 b<1 (random + quarter-step a)")
score([(F(r[0]),F(r[1]),F(r[2]),r[3]) for r in d2 if r[1]=="3fefffffffffffff"],"E2 unit")
score([(F(r[0][0]),F(r[0][1]),F(r[0][2]),r[0][3]) for r in d8],"E8 ladder")
score([(F(r[0][0]),F(r[0][1]),F(r[0][2]),r[0][3]) for r in d12],"E12 ties")
score([(F(r[0]),F(r[1]),F(r[2]),r[3]) for r in d14],"E14 ladder shapes at random x")
