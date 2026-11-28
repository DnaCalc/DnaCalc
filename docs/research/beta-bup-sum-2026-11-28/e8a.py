import json, math
from infer import *
data=json.load(open(W+"e8.json"))
U=F("400fe6057c8de000"); ulp=Fr(2)**-51
print("offsets from the unit-ratio exact sum, in ulp(S): Excel candidates | true sum with this b | true sum with ratios from stored a+b")
for (ah,bh,xh,sc),j in data:
    if j not in (51,50,49,48,47,46,45): continue
    a=F(ah);bb=F(bh);x=F(xh)
    st=strue(a,bb,x)
    apb=S(X(a+bb))
    st2=strue(a,apb-a,x)      # ratios with the stored a+b
    cs=[int((F(c)-U)/ulp) for c in sc]
    print("j %2d a %5.2f  excel %-12s true %+7.2f  true(stored a+b) %+7.2f"%(j,float(a),cs,float((st-U)/ulp),float((st2-U)/ulp)))
