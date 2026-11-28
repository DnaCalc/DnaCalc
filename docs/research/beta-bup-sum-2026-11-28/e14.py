"""E14: the ladder shapes that fail at x = 0.75, at random x (no ties in the Horner). Which coefficient array?"""
import json, random, math, itertools
from collections import Counter, defaultdict
from infer import *
from g1 import st
from g3 import evalA
U=Fr(2)**-53
random.seed(1414)
shapes=[(5.25,50),(5.5,50),(6.0,50),(14.0,49),(5.0,50),(4.75,50),(3.5,50),(7.25,49),(4.25,49)]
xs=[random.uniform(0.70,0.90) for _ in range(60)]
cases=[(a,1.0-2.0**-j,x) for a,j in shapes for x in xs]
def qmodel(a,bb):
    apb=st(a+bb); ap1=st(a+1)
    return [int((1-st(st(apb+k)/st(ap1+k)))/U) for k in range(19)]
def S_q(q,x):
    c=Fr(1); C=[c]
    for k in range(19): c=st(c*(1-q[k]*U)); C.append(c)
    return evalA(C,x)     # last term exact power (close enough for a 60-row count)
if __name__=="__main__":
    pred={"%s"%a:qmodel(Fr(a),Fr(1.0-2.0**-j)) for a,j in shapes}
    print("frozen sha256",freeze("e14",{"text":"E14: expectation: the modelled q arrays (RNE additions) hold at random x at least 95% per shape; "
        "if a shape fails, the alternative arrays (first ratio only, second only, exact additions) are scored on the same rows.","q":pred,
        "cases":[(b(a),b(bb),b(x)) for a,bb,x in cases]}))
    res=collect(cases)
    json.dump(res,open(W+"e14.json","w"))
    i=0
    for a,j in shapes:
        q=pred["%s"%a]
        alts={"model":q}
        nz=[k for k in range(19) if q[k]]
        for k in nz:
            for d in (-1,1):
                qq=list(q); qq[k]+=d; alts["q[%d]%+d"%(k,d)]=qq
        # first zero after the non-zeros made 1
        z=[k for k in range(19) if q[k]==0]
        if z:
            qq=list(q); qq[z[0]]=1; alts["q[%d]=1"%z[0]]=qq
        sc=Counter(); n=0
        for (ah,bh,xh,cands) in res[i:i+len(xs)]:
            if not cands: continue
            n+=1
            for nm,qq in alts.items():
                if H(S_q(qq,F(xh))) in cands: sc[nm]+=1
        i+=len(xs)
        print("a=%-5s j=%d q=%s rows %d :"%(a,j,"".join(map(str,q)),n), ", ".join("%s %d"%kv for kv in sc.most_common(6)))
