"""exact delta at direct-arm b-edges: X = u*|S|, u = exp(-z) z^b /Gamma(b) * Gamma(a+b)/(Gamma(a) nu^b); j0 ~ needs Q(b,z)/r: for z~700, j0 = q/r ~ asymptotic sum_{k} (b-1)(b-2)..(b-k)/z^k /z """
import json,sys
from hp import *
import os
NOJ=bool(os.environ.get("NOJ"))
def j0_asym(b,z):
    s=D(0); t=D(1)/z
    for k in range(0,60):
        s+=t; t*= (b-1-k)/z
        if abs(t)<D(10)**-45: break
    return s
def X_exact(xh,ah,bh):
    x=D(f(xh)); a=D(f(ah)); b=D(f(bh)); nu=a+(b-1)/2; lnx=x.ln(); z=-nu*lnx
    lu=-z+b*z.ln()-lgam(b)+lgam(a+b)-lgam(a)-b*nu.ln()
    j0=j0_asym(b,z)
    T=S_terms(b,z,nu,lnx,K=30,j0=(None if NOJ else j0))
    # sum until tiny
    S=D(0)
    for t in T:
        S+=t
        if abs(t)<abs(S)*D(10)**-30: break
    return lu.exp()*S, z, nu, lnx, lu
if __name__=="__main__":
    d=json.load(open(f"bedges_{sys.argv[1]}.json")); out=[]
    DM=D(2)**-1022
    for e in d["edges"]:
        if not e["ok"]: continue
        X,z,nu,lnx,lu=X_exact(e["x"],e["a"],e["b_hi"]); Xl=X_exact(e["x"],e["a"],e["b_lo"])[0]
        out.append((e["x"],e["a"],e["b_hi"],float((abs(X)/DM-1)*D(2)**52),float((abs(Xl)/DM-1)*D(2)**52),float(z)))
    json.dump(out,open(f"bdelta_{sys.argv[1]}.json","w"))
    import collections
    g=collections.defaultdict(list)
    for o in out: g[o[0]].append(o[3])
    for k,v in g.items():
        v.sort(); print(f(k),"n",len(v),"delta_hi min %.1f med %.1f max %.1f"%(v[0],v[len(v)//2],v[-1]), "sign S", )
    print([ (round(o[3],1),round(o[4],1)) for o in out[:12]])
