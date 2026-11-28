"""H*: r_0 = apb/ap1 direct; for k >= 1 operands (apb + i) - 1 and (ap1 + i) - 1 with i = k + 1. Python Horner; last term exact power."""
import json, math, sys, itertools
from collections import Counter
from infer import *
from g1 import st
from g3 import evalA
def coefs(a,bb,kind):
    apb=st(a+bb); ap1=st(a+1); c=Fr(1); C=[c]
    for k in range(19):
        i=k+1
        if kind=="l/l" or (kind=="H*" and k==0): num=st(apb+k); den=st(ap1+k)
        elif kind in ("H*","i-1/i-1"): num=st(st(apb+i)-1); den=st(st(ap1+i)-1)
        elif kind=="H*num only":
            num=st(apb+k) if k==0 else st(st(apb+i)-1); den=st(ap1+k)
        elif kind=="H*den only":
            den=st(ap1+k) if k==0 else st(st(ap1+i)-1); num=st(apb+k)
        c=st(c*st(num/den)); C.append(c)
    return C
KS=["l/l","i-1/i-1","H*","H*num only","H*den only"]
def score(rows,label):
    res=Counter(); n=0
    for a,bb,x,sc in rows:
        if not sc: continue
        n+=1
        for k in KS:
            if H(evalA(coefs(a,bb,k),x)) in sc: res[k]+=1
    print("%-34s rows %5d  "%(label,n)+"  ".join("%s: %d"%(k,res[k]) for k in KS))
if __name__=="__main__":
    d2=json.load(open(W+"e2-S.json")); d8=json.load(open(W+"e8.json")); d12=json.load(open(W+"e12.json")); d14=json.load(open(W+"e14.json")); d15=json.load(open(W+"e15.json"))
    score([(F(r[0]),F(r[1]),F(r[2]),r[3]) for r in d15],"E15 tie shapes, random x")
    score([(F(r[0]),F(r[1]),F(r[2]),r[3]) for r in d14],"E14 ladder shapes, random x")
    score([(F(r[0]),F(r[1]),F(r[2]),r[3]) for r in d2 if r[1]!="3fefffffffffffff"],"E2 b<1")
    score([(F(r[0]),F(r[1]),F(r[2]),r[3]) for r in d2 if r[1]=="3fefffffffffffff"],"E2 unit")
    score([(F(r[0][0]),F(r[0][1]),F(r[0][2]),r[0][3]) for r in d8],"E8 ladder x=.75")
    score([(F(r[0][0]),F(r[0][1]),F(r[0][2]),r[0][3]) for r in d12],"E12 ties x=.75")
