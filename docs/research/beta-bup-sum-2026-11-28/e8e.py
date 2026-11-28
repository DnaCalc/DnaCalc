import json, math
from infer import *
exec(open(W+"e8d.py").read().split("models=[")[0].split("js=[")[1].split("\n",1)[1])
data=json.load(open(W+"e8.json"))
U=F("400fe6057c8de000"); ulp=Fr(2)**-51
for (ah,bh,xh,sc),j in data:
    if j not in (49,48,46,45,44): continue
    a=F(ah);bb=F(bh);x=F(xh)
    cs=[int((F(c)-U)/ulp) for c in sc]
    out=[]
    for mo in ["c*st(n/d)","exact->st","Pn/Pd","st(c*n)/d"]:
        cf=coefs(a,bb,mo); out.append(int((F(horner(cf,x,True))-U)/ulp))
    # exact value of the M1-coefficient polynomial
    cf=coefs(a,bb,"c*st(n/d)"); ex=sum(c*x**m for m,c in enumerate(cf))
    flag="" if out[0] in cs else "  <-- M1 miss"
    print("j %2d a %5.2f excel %-12s M1 %4d exactc %4d PnPd %4d cnd %4d | exact poly(M1 coefs) %+8.2f true %+8.2f%s"%(j,float(a),cs,out[0],out[1],out[2],out[3],float((ex-U)/ulp),float((strue(a,bb,x)-U)/ulp),flag))
