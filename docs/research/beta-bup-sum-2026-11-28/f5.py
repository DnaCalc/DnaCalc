"""Unit-ratio rows: programs whose rounding errors enter with one less power of x."""
import json, math
from collections import Counter
from infer import *
S6=json.load(open(W+"e6-S.json"))
def st(q): return S(X(q))
def nest(x,n,stored_last=True):
    s=Fr(1)
    for k in range(n): s=st(1+st(x*s))
    return s
progs={}
def P(name):
    def deco(fn): progs[name]=fn; return fn
    return deco
@P("base: 18 nest, S=st(1+x*s)")
def _(x): return st(1+X(x*nest(x,18)))
@P("A: S=st(s18 + x^19 exact)")
def _(x): return st(nest(x,18)+x**19)
@P("A2: S=st(s18 + st(x^19))")
def _(x): return st(nest(x,18)+st(x**19))
@P("A3: s17 + x^18 + x^19 exact")
def _(x): return st(nest(x,17)+x**18+x**19)
@P("A4: st(s17 + x^18) + x^19")
def _(x): return st(st(nest(x,17)+x**18)+x**19)
@P("B: forward exact powers binary64 adds")
def _(x):
    w=Fr(1)
    for m in range(1,20): w=st(w+x**m)
    return w
@P("C: d fwd ext, s_k = st(1+st(x*s)) then + d19")
def _(x):
    d=Fr(1)
    for m in range(19): d=X(d*x)
    return st(nest(x,18)+d)
@P("D: d fwd stored, + d19")
def _(x):
    d=Fr(1)
    for m in range(19): d=st(d*x)
    return st(nest(x,18)+d)
res=Counter(); n=0
miss={k:[] for k in progs}
for xh,sc in S6.items():
    if len(sc)!=1: continue
    n+=1; x=F(xh)
    for k,fn in progs.items():
        if H(fn(x))==sc[0]: res[k]+=1
        else: miss[k].append(xh)
print("x with one candidate:",n)
for k in progs: print("%-45s %d"%(k,res[k]))
json.dump(miss,open(W+"f5-miss.json","w"))
