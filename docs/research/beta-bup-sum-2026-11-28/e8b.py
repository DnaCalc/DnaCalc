import json, math
from infer import *
exec(open(W+"e8.py").read().split("hyp=[")[0].split("res=collect(cases)")[1].split("json.dump")[1].split("\n",1)[1])
data=json.load(open(W+"e8.json"))
U=F("400fe6057c8de000"); ulp=Fr(2)**-51
hs=[("st",0,True),("st",1,True),("st",2,True),("ext",0,True),("ext",1,True),("ext",2,True)]
print("j a | excel | true | "+" ".join("%s%d"%(h[0],h[1]) for h in hs))
for (ah,bh,xh,sc),j in data:
    if j not in (50,49,48): continue
    a=F(ah);bb=F(bh);x=F(xh)
    cs=[int((F(c)-U)/ulp) for c in sc]
    pr=[int((F(prog(a,bb,x,*h))-U)/ulp) for h in hs]
    print("j %2d a %5.2f  excel %-10s true %+7.2f  preds %s"%(j,float(a),cs,float((strue(a,bb,x)-U)/ulp),pr))
