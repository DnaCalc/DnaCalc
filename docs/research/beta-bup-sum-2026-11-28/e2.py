import random, json, math
from collections import Counter
from lbt import *
from fractions import Fraction as Fr
random.seed(202)
avals=[random.uniform(1.2,15.0) for _ in range(150)]+[k/4 for k in range(6,61) if k!=4]
bvals=[f("3fefffffffffffff"),0.5,0.25,0.75]
xvals=[0.75,0.875]
cases=[(a,bb,x) for x in xvals for bb in bvals for a in avals]
one=b(1.0); zero=b(0.0)
# frozen prediction (text + current-model totals)
lines=[f"bup140 {b(a)} {b(bb)} {b(x)} {b(1.0-x)}" for a,bb,x in cases]
ours=rust(lines,"e2")
pred={"text":"E2: for b=1-2^-53 and x=0.75 the current model (V0) predicts S = 4-3^20/2^38 exactly for all a. "
 "My expectation: Excel's implied S at fixed (x,b=1-2^-53) is one and the same double for all a (function of x only); "
 "whether it equals the exact value decides between multiplied powers (exact) and exp(m ln x)-style powers (not exact).",
 "T":[o[8] for o in ours]}
print("frozen sha256",freeze("e2",pred))
T=ask("BETA.DIST",[(b(x),b(a),b(bb),one) for a,bb,x in cases])
P=ask("BETA.DIST",[(b(x),b(a+20),b(bb),one) for a,bb,x in cases])
D=ask("BETA.DIST",[(b(x),b(a),b(bb),zero) for a,bb,x in cases])
json.dump({"cases":[(b(a),b(bb),b(x)) for a,bb,x in cases],"T":T,"P":P,"D":D,"ours":ours},open(W+"e2.json","w"))
print("T exact vs ours",sum(1 for t,o in zip(T,ours) if t==o[8]),"of",len(cases))
print("D exact vs ours",sum(1 for t,o in zip(D,ours) if t==o[0]),"of",len(cases))
