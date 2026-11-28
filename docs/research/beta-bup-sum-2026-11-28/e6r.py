import json, math, itertools
from infer import *
S6=json.load(open(W+"e6-S.json"))
rows=[(F(xh),F(sc[0])) for xh,sc in S6.items() if len(sc)==1][:900]
def hornA(x,n):
    s=Fr(1)
    for k in range(n): s=S(X(1+S(X(x*s))))
    return s
res=[]
pre=[(x,t,hornA(x,17)) for x,t in rows]
def run(nm,fn):
    ok=sum(1 for x,t,s17 in pre if fn(x,s17)==t); res.append((ok,nm))
for ust in (0,1):
    def U(x,s17,ust=ust):
        u=X(x*s17); return S(u) if ust else u
    run(f"f1 u{ust}",lambda x,s,U=U: S(X(1+X(x*S(X(1+U(x,s)))))))
    run(f"f2 u{ust}",lambda x,s,U=U: S(X(X(1+x)+X(x*U(x,s)))))
    run(f"f3 u{ust}",lambda x,s,U=U: S(X(S(X(1+x))+X(x*U(x,s)))))
    run(f"f4 u{ust}",lambda x,s,U=U: S(X(1+X(x+X(x*U(x,s))))))
    run(f"f5 u{ust}",lambda x,s,U=U: S(X(1+S(X(x+X(x*U(x,s)))))))
    run(f"f6 u{ust}",lambda x,s,U=U: S(X(X(1+x)+S(X(x*U(x,s))))))
    run(f"f7 u{ust}",lambda x,s,U=U: S(X(S(X(1+x))+S(X(x*U(x,s))))))
    run(f"f9 u{ust}",lambda x,s,U=U: S(X(1+S(X(x+S(X(x*U(x,s))))))))
    run(f"f10 u{ust}",lambda x,s,U=U: S(X(1+X(x*X(1+U(x,s))))))
    run(f"f11 u{ust}",lambda x,s,U=U: S(X(1+X(X(x*X(1+U(x,s)))))))
res.sort(reverse=True)
for r in res: print(r)
