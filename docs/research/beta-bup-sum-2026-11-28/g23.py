"""Mid-k rows: Horner over the terms before index kk, then the remaining terms forward as c_i * pow(x, i)."""
import json, math, sys
from collections import Counter
from infer import *
from g1 import st
from g22 import coefs, horner, P
d=json.load(open(W+"e17.json"))
def split(C,x,n,kk):
    """Horner over 0..kk-1 (kk>=1), then forward terms kk..n-1"""
    if kk<=0: w=Fr(1); start=1
    else: w=horner(C,x,0,kk-1); start=kk
    for i in range(start,n): w=st(w+st(C[i]*P(x,i)))
    return w
res=Counter(); n_=0
for i,r in d.items():
    a,bb,x,y=F(r["a"]),F(r["b"]),F(r["x"]),F(r["y"]); n=r["n"]; k=r["k"]
    C=coefs(a,bb,n); n_+=1
    rr=(bb-1)*x/y-a
    for dk in (-2,-1,0,1,2):
        kk=k+dk
        if 0<=kk<=n-1 and H(split(C,x,n,kk)) in r["S"]: res["Horner 0..k%+d-1 then forward"%dk]+=1
    kc=math.ceil(rr); 
    if 0<=kc<=n-1 and H(split(C,x,n,kc)) in r["S"]: res["kk=ceil(r)"]+=1
    kr=round(float(rr))
    if 0<=kr<=n-1 and H(split(C,x,n,kr)) in r["S"]: res["kk=round(r)"]+=1
print("rows",n_)
for k,v in res.most_common(): print("  %-40s %d"%(k,v))
