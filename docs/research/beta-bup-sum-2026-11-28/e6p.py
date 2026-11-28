import json, math
from collections import Counter
from infer import *
S6=json.load(open(W+"e6-S.json"))
rows=[(F(xh),F(sc[0])) for xh,sc in S6.items() if len(sc)==1][:900]
def hornA(x,n,init=Fr(1)):
    s=init
    for k in range(n): s=S(X(1+S(X(x*s))))
    return s
def pw(x,m):
    p=Fr(1)
    for i in range(m): p=S(X(p*x))
    return p
progs={}
progs["H1 (18A+E)"]=lambda x: S(X(1+X(x*hornA(x,18))))
progs["A19"]=lambda x: hornA(x,19)
def U1(x,mode):
    xx=S(X(x*x)); E=hornA(xx,9)
    if mode==0: return S(X(E+S(X(x*E))))
    if mode==1: return S(X(E+X(x*E)))
    if mode==2: return S(X(S(X(1+x))*E))
progs["x2 E+st(xE)"]=lambda x:U1(x,0); progs["x2 E+X(xE)"]=lambda x:U1(x,1); progs["x2 (1+x)E"]=lambda x:U1(x,2)
def bwd(x):
    p=[Fr(1)]
    for m in range(1,20): p.append(S(X(p[-1]*x)))
    w=p[19]
    for m in range(18,-1,-1): w=S(X(w+p[m]))
    return w
progs["bwd stored"]=bwd
def U7(x):
    A=hornA(x,9); p10=pw(x,10); return S(X(A+S(X(p10*A))))
progs["two-level 10+10"]=U7
def closed(x):
    y=1-x; p=pw(x,20); return S(X(S(X(1-p))/y))
progs["closed (1-x^20)/y"]=closed
def hornLastTwo(x):  # 17A then S = st(1 + X(x*X(1+X(x*s17))))
    s=hornA(x,17); return S(X(1+X(x*X(1+X(x*s)))))
progs["17A + 2 unrounded"]=hornLastTwo
def hornB(x): # 17A, then s18 = st(1+X(x s17)) (E), S = st(1+X(x s18))
    s=hornA(x,17); s=S(X(1+X(x*s))); return S(X(1+X(x*s)))
progs["17A+E+E"]=hornB
def hornC(x): # 17 A, s18 = X(1+st(x s17)) unrounded sum, S = st(1+X(x*s18))
    s=hornA(x,17); s=X(1+S(X(x*s))); return S(X(1+X(x*s)))
progs["17A+B+E"]=hornC
def hornD(x): # S = st( st(1+x) + X(x*x*...)) : 1 + x + x^2*s17
    s=hornA(x,17); return S(X(S(X(1+x))+X(X(x*x)*s)))
progs["(1+x)+x2*s17"]=hornD
def hornE(x):
    s=hornA(x,17); return S(X(X(1+x)+X(S(X(x*x))*s)))
progs["(1+x)+st(x2)*s17"]=hornE
for nm,fn in progs.items():
    ok=sum(1 for x,t in rows if fn(x)==t)
    print("%-22s %d / %d"%(nm,ok,len(rows)))
