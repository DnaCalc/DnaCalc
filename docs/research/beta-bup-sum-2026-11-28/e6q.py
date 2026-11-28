import json, math, itertools
from collections import Counter
from infer import *
S6=json.load(open(W+"e6-S.json"))
rows=[(F(xh),F(sc[0])) for xh,sc in S6.items() if len(sc)==1][:900]
def hornA(x,n):
    s=Fr(1)
    for k in range(n): s=S(X(1+S(X(x*s))))
    return s
res=[]
def run(nm,fn):
    ok=sum(1 for x,t in rows if fn(x)==t); res.append((ok,nm))
# all-steps variants using y
def allY(x,form,n=19,lastE=False):
    y=1-x; s=Fr(1)
    for k in range(n):
        if form==0: s=S(X(S(X(1+s))-S(X(y*s))))        # (1+s) - y*s, all stored
        elif form==1: s=S(X(X(1+s)-X(y*s)))            # single store
        elif form==2: s=S(X(1+S(X(s-S(X(y*s))))))      # 1 + (s - y s)
        elif form==3: s=S(X(1+X(s-S(X(y*s)))))
        elif form==4: s=S(X(S(X(1+s))-X(y*s)))
    return s
for fm in range(5): run("allsteps y-form %d"%fm, lambda x,fm=fm: allY(x,fm))
# final-step-only variants on top of 18 A steps
def fin(x,form):
    y=1-x; s=hornA(x,18)
    if form==0: return S(X(S(X(1+s))-S(X(y*s))))
    if form==1: return S(X(X(1+s)-X(y*s)))
    if form==2: return S(X(1+X(s-S(X(y*s)))))
    if form==3: return S(X(1+X(s-X(y*s))))
    if form==4: return S(X(S(X(1+s))-X(y*s)))
for fm in range(5): run("18A + final y-form %d"%fm, lambda x,fm=fm: fin(x,fm))
run("H1",lambda x: S(X(1+X(x*hornA(x,18)))))
res.sort(reverse=True)
for r in res: print(r)
