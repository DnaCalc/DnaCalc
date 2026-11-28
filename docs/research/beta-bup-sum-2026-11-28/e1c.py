import json, itertools, sys
from collections import Counter
from lbt import *
from sums import *
d=json.load(open(W+"e1.json"))
zs=d["zs"];T=d["T"];P=d["P"];ours=d["ours"]
def nxt(h,k): return "%016x"%(int(h,16)+k)
def add_st(wh,ph): return H(X(F(wh)+F(ph)))
def mul_st(ah,bh): return H(X(F(ah)*F(bh)))
def wc(t,p):
    w0=H(F(t)-F(p))
    return [nxt(w0,k) for k in range(-6,7) if add_st(nxt(w0,k),p)==t]
def scands(first,wset):
    out=set()
    for w in wset:
        s0=H(F(w)/F(first))
        for k in range(-3,4):
            if mul_st(first,nxt(s0,k))==w: out.add(nxt(s0,k))
    return out
rows=[]
for z,t,p,o in zip(zs,T,P,ours):
    sc=scands(o[3],wc(t,p))
    rows.append((z,sorted(sc),o[4]))
json.dump(rows,open(W+"e1-S.json","w"))
print("S cand set sizes",Counter(len(r[1]) for r in rows))
print("ours in set",sum(1 for r in rows if r[2] in r[1]))
offs=Counter()
for z,sc,so in rows:
    if so in sc: offs[0]+=1
    else:
        lo=min(int(c,16) for c in sc);hi=max(int(c,16) for c in sc);v=int(so,16)
        offs[v-lo if v<lo else v-hi]+=1
print(sorted(offs.items()))
