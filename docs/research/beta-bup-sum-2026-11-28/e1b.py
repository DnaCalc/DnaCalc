import json, math
from collections import Counter
from lbt import *
d=json.load(open(W+"e1.json"))
zs=d["zs"];T=d["T"];P=d["P"];ours=d["ours"]
def nxt(h,k): return "%016x"%(int(h,16)+k)
def add_st(wh,ph): return H(X(F(wh)+F(ph)))
def mul_st(ah,bh): return H(X(F(ah)*F(bh)))
def wc(t,p):
    w0=H(F(t)-F(p))
    return [nxt(w0,k) for k in range(-6,7) if add_st(nxt(w0,k),p)==t]
def reach(first,wset):
    # is there a double S with st(first*S) in wset?
    for w in wset:
        s0=H(F(w)/F(first))
        for k in range(-3,4):
            if mul_st(first,nxt(s0,k))==w: return True
    return False
res=Counter()
for shift in (0,1,-1,2,-2,3):
    un=0;n=0
    for z,t,p,o in zip(zs,T,P,ours):
        c=wc(t,p)
        if len(c)!=1: continue
        n+=1
        if not reach(o[3],[nxt(c[0],shift)]): un+=1
    print("shift",shift,"unreachable",un,"of",n)
