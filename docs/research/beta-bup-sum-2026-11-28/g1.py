"""Skeleton A with real ratios: degree-18 nest plus the last term; score on E1 (a=12.5,b=0.5), E8 ladder, E2."""
import json, math, sys
from collections import Counter, defaultdict
from infer import *
def st(q): return S(X(q))
def ratios(a,bb,n=20):
    apb=st(a+bb); ap1=st(a+1)
    out=[]
    for k in range(n-1):
        num=st(apb+k); den=st(ap1+k); out.append((num,den,st(num/den)))
    return out
def coefs(R):
    c=Fr(1); out=[c]
    for num,den,r in R:
        c=st(c*r); out.append(c)
    return out
V={}
def P(name):
    def deco(fn): V[name]=fn; return fn
    return deco
# --- nest forms for terms 0..18, then the last term
def nest_r(R,x,top,form):
    s=Fr(1)
    for k in range(top-1,-1,-1):
        num,den,r=R[k]
        if form=="r*(x*s)": t=st(r*st(x*s))
        elif form=="(r*x)*s": t=st(st(r*x)*s)
        elif form=="(r*s)*x": t=st(st(r*s)*x)
        elif form=="reg": t=X(X(r*x)*s)
        s=st(1+t)
    return s
def horner_c(C,x,top):
    s=C[top]
    for m in range(top-1,-1,-1): s=st(C[m]+st(x*s))
    return s
def lastterm(R,C,x,kind):
    if kind=="c19*x^19": return X(C[19]*x**19)
    if kind=="st(c19*x^19)": return st(C[19]*x**19)
    if kind=="dfwd st(st(r*x)*d)":
        d=Fr(1)
        for num,den,r in R: d=st(st(r*x)*d)
        return d
    if kind=="dfwd st(r*st(x*d))":
        d=Fr(1)
        for num,den,r in R: d=st(r*st(x*d))
        return d
    if kind=="dfwd ext":
        d=Fr(1)
        for num,den,r in R: d=X(X(r*x)*d)
        return d
    if kind=="exact":
        d=Fr(1)
        for num,den,r in R: d=d*num/den*x
        return d
for form in ("r*(x*s)","(r*x)*s","(r*s)*x","reg"):
    for kind in ("c19*x^19","dfwd st(st(r*x)*d)","dfwd st(r*st(x*d))","dfwd ext","exact"):
        V["nest18[%s] + %s"%(form,kind)]=(lambda form,kind: lambda R,C,x: st(nest_r(R,x,18,form)+lastterm(R,C,x,kind)))(form,kind)
for kind in ("c19*x^19","st(c19*x^19)","dfwd st(st(r*x)*d)","dfwd st(r*st(x*d))","dfwd ext","exact"):
    V["horner18[c] + %s"%kind]=(lambda kind: lambda R,C,x: st(horner_c(C,x,18)+lastterm(R,C,x,kind)))(kind)
V["horner19[c] (old)"]=lambda R,C,x: st(C[0]+X(x*horner_c(C,x,19)*0+x*hc19(C,x)))
def hc19(C,x):
    s=C[19]
    for m in range(18,0,-1): s=st(C[m]+st(x*s))
    return s
def score(rows,label):
    res=Counter(); n=0
    for a,bb,x,sc in rows:
        if not sc: continue
        n+=1; R=ratios(a,bb); C=coefs(R)
        for k,fn in V.items():
            if H(fn(R,C,x)) in sc: res[k]+=1
    print("==",label,"rows",n)
    for k,v in res.most_common(12): print("   %-50s %d"%(k,v))
    return res
if __name__=="__main__":
    which=sys.argv[1] if len(sys.argv)>1 else "e1"
    if which=="e1":
        d=json.load(open(W+"e1-S.json"))[:int(sys.argv[2]) if len(sys.argv)>2 else 400]
        score([(Fr(25,2),Fr(1,2),F(z),sc) for z,sc,_ in d],"E1 a=12.5 b=0.5")
    elif which=="e8":
        d=json.load(open(W+"e8.json"))
        for jj in ([49,48,47,46,45,44],[42,40,36,30],[20,10,3,2,1]):
            score([(F(ah),F(bh),F(xh),sc) for (ah,bh,xh,sc),j in d if j in jj],"E8 rungs %s"%jj)
    elif which=="e2":
        d=json.load(open(W+"e2-S.json"))
        score([(F(r[0]),F(r[1]),F(r[2]),r[3]) for r in d if r[1]!="3fefffffffffffff"][:400],"E2 non-unit")
