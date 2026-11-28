import json, math, itertools
from collections import Counter, defaultdict
from infer import *
data=json.load(open(W+"e8.json"))
js=[53,52,51,50,49,48,47,46,45,44,42,40,36,30,20,10,3,2,1]
def st(q): return S(X(q))
def coefs(a,bb,model,n=20):
    apb=st(a+bb); ap1=st(a+1); c=Fr(1); out=[Fr(1)]; pn=Fr(1); pd=Fr(1)
    for m in range(1,n):
        k=m-1; num=st(apb+k); den=st(ap1+k)
        if model=="c*st(n/d)": c=st(c*st(num/den))
        elif model=="st(c*n)/d": c=st(st(c*num)/den)
        elif model=="st(c/d)*n": c=st(st(c/den)*num)
        elif model=="c*(n/d) ext": c=st(c*X(num/den))
        elif model=="c/st(d/n)": c=st(c/st(den/num))
        elif model=="Pn/Pd": pn=st(pn*num); pd=st(pd*den); c=st(pn/pd)
        elif model=="exact->st": c=None
        out.append(c)
    if model=="exact->st":
        c=Fr(1); out=[Fr(1)]
        for m in range(1,n):
            k=m-1; c=c*st(apb+k)/st(ap1+k); out.append(st(c))
    return out
def horner(cf,x,last_unrounded):
    s=cf[-1]
    for m in range(len(cf)-2,-1,-1):
        if m==0 and last_unrounded: s=st(cf[m]+X(x*s))
        else: s=st(cf[m]+st(x*s))
    return H(s)
def fwd(cf,x):
    p=Fr(1); w=Fr(1)
    for m in range(1,len(cf)):
        p=st(p*x); w=st(w+st(cf[m]*p))
    return H(w)
models=["c*st(n/d)","st(c*n)/d","st(c/d)*n","c*(n/d) ext","c/st(d/n)","Pn/Pd","exact->st"]
score=Counter(); byj=defaultdict(Counter)
for (ah,bh,xh,sc),j in data:
    if not sc: continue
    for mo in models:
        cf=coefs(F(ah),F(bh),mo)
        for lu in (True,False):
            if horner(cf,F(xh),lu) in sc: score[(mo,"horner",lu)]+=1; byj[j][(mo,"horner",lu)]+=1
        if fwd(cf,F(xh)) in sc: score[(mo,"fwd",0)]+=1; byj[j][(mo,"fwd",0)]+=1
for k,v in score.most_common(): print("%-34s %3d  by j: %s"%(str(k),v,[byj[j][k] for j in js]))
