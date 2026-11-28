"""E12: ties in ap1+k. Odd-mantissa a just below a binade crossing, b = 1-2^-j, x = 0.75.
Three frozen models for the additions: RNE both (base), exact both (register), den RNE with num = den-(1-b)."""
import json, math, sys, itertools, random
from collections import Counter, defaultdict
from infer import *
from g1 import st
from g3 import evalA
def model(a,bb,x,kind):
    apb=st(a+bb); ap1=st(a+1); c=Fr(1); C=[c]
    for k in range(19):
        if kind=="RNE": r=st(st(apb+k)/st(ap1+k))
        elif kind=="exact": r=st(X(apb+k)/X(ap1+k))
        elif kind=="numfromden": dd=st(ap1+k); r=st(st(dd+st(bb-1))/dd)
        elif kind=="allreg": r=st(X(a+bb+k)/X(a+1+k))
        c=st(c*r); C.append(c)
    return evalA(C,x)
random.seed(1212)
cases=[]
def add(base,ulp,j,tag):
    for off in (0,1,2,3,5,7):
        cases.append((base+off*ulp,1.0-2.0**-j,0.75,tag,off,j))
for base in (6.25,6.5,6.75,6.0625,6.9375):
    for j in (50,49,48): add(base,2.0**-50,j,"[6,7)->8")
for base in (14.25,14.5,14.75,14.0625):
    for j in (49,48,47): add(base,2.0**-49,j,"[14,15)->16")
for base in (2.25,2.5,2.75):
    for j in (51,50,49): add(base,2.0**-51,j,"[2,3)->4")
for base in (5.25,5.5,4.75,4.25):      # crossing at k=2,3
    for j in (50,49): add(base,2.0**-50,j,"[4,6)->8 later k")
if __name__=="__main__":
    KINDS=["RNE","exact","numfromden","allreg"]
    pred=[{k:H(model(Fr(a),Fr(bb),Fr(x),k)) for k in KINDS} for a,bb,x,_,_,_ in cases]
    txt=("E12 frozen 2026-11-28: skeleton A (Horner c0..c18 binary64 + c19*x^19). Expectation: base RNE "
         "matches at least 80% of rows; the E2 random-a rows say neither RNE nor exact is right at a tie in ap1+k "
         "(20% misses each), so I expect a visible share of odd-offset rows to fail under both and the q pattern to show a third rule.")
    print("frozen sha256",freeze("e12",{"text":txt,"cases":[(b(a),b(bb),b(x)) for a,bb,x,_,_,_ in cases],"pred":pred}))
    res=collect([(a,bb,x) for a,bb,x,_,_,_ in cases])
    json.dump([(r,c[3],c[4],c[5]) for r,c in zip(res,cases)],open(W+"e12.json","w"))
    score=Counter(); n=0; bytag=defaultdict(Counter)
    for (ah,bh,xh,sc),p,c in zip(res,pred,cases):
        if not sc: continue
        n+=1
        for k in KINDS:
            if p[k] in sc: score[k]+=1; bytag[(c[3],c[4]%2)][k]+=1
        bytag[(c[3],c[4]%2)]["n"]+=1
    print("rows with candidates",n,dict(score))
    for k in sorted(bytag): print(k,dict(bytag[k]))
