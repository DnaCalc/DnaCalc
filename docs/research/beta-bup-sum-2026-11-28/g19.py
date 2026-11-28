import json, math
from infer import *
from g1 import st
from g13 import coefs, ev
e1=json.load(open(W+"e1-S.json"))
C=coefs(Fr(25,2),Fr(1,2))
miss=[]
for z,sc,_ in e1:
    x=F(z)
    s=C[18]
    for m in range(17,-1,-1): s=st(C[m]+st(x*s))
    t=C[19]*x**19; v=s+t; S=st(v)
    if H(S) in sc: continue
    ulp=Fr(2)**(math.frexp(float(S))[1]-53)
    frac=float((v-S)/ulp)
    need=[int(c,16)-int(H(S),16) for c in sc]
    # perturbation of the last term (in ulps of the term) needed to cross
    tu=Fr(2)**(math.frexp(float(t))[1]-53)
    miss.append((float(x),need,frac,float(t/ulp),float((Fr(1,2)-abs(Fr(frac)))*ulp/tu)))
print(len(miss))
for m in sorted(miss): print("z=%.5f excel-model %s  unrounded frac %+.4f  term/ulp(S) %.3g  term-ulps to midpoint %.2f"%m)
