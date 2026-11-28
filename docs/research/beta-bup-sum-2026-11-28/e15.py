"""E15: E12's shapes (odd-mantissa a at binade crossings, b = 1-2^-j) at random x: read the coefficient arrays without Horner ties."""
import json, random, math, itertools, sys
from collections import Counter, defaultdict
from infer import *
from g1 import st
from g3 import evalA
from e12 import cases as c12
random.seed(1515)
shapes=sorted(set((c[0],c[1],c[3],c[4],c[5]) for c in c12))
xs=[random.uniform(0.70,0.90) for _ in range(30)]
cases=[(a,bb,x) for a,bb,_,_,_ in shapes for x in xs]
def coefs(a,bb,nk,dk):
    apb=st(a+bb); ap1=st(a+1); c=Fr(1); C=[c]
    for k in range(19):
        i=k+1
        num={"l":lambda: st(apb+k),"i-1":lambda: st(st(apb+i)-1),"x":lambda: X(apb+k)}[nk]()
        den={"l":lambda: st(ap1+k),"i-1":lambda: st(st(ap1+i)-1),"x":lambda: X(ap1+k)}[dk]()
        c=st(c*st(num/den)); C.append(c)
    return C
KS=[("l","l"),("i-1","i-1"),("i-1","l"),("l","i-1"),("x","x")]
if __name__=="__main__":
    if not os.path.exists(W+"e15.json"):
        print("frozen sha256",freeze("e15",{"text":"E15: two candidate readings of the ratio operands, (apb + l)/(ap1 + l) and ((apb + i) - 1)/((ap1 + i) - 1); "
          "E14 (few-bit a, 540 of 540) favours the second, E12 at x = 0.75 the first. Expectation: at random x neither holds every shape; "
          "the per-shape table will show which operand (numerator or denominator) follows which reading.",
          "cases":[(b(a),b(bb),b(x)) for a,bb,x in cases]}))
        res=collect(cases); json.dump(res,open(W+"e15.json","w"))
    res=json.load(open(W+"e15.json"))
    tot=Counter(); i=0; lines=[]
    for a,bb,tag,off,j in shapes:
        sc=Counter(); n=0
        Cs={k:coefs(Fr(a),Fr(bb),*k) for k in KS}
        for (ah,bh,xh,cands) in res[i:i+len(xs)]:
            if not cands: continue
            n+=1
            for k in KS:
                if H(evalA(Cs[k],F(xh))) in cands: sc[k]+=1
        i+=len(xs)
        for k in KS: tot[k]+=sc[k]
        tot["n"]+=n
        lines.append("%-18s a=%.4f+%d j=%d n=%d  "%(tag,a,off,j,n)+" ".join("%s/%s:%d"%(k[0],k[1],sc[k]) for k in KS))
    print(dict((str(k),v) for k,v in tot.items()))
    if len(sys.argv)>1: print("\n".join(lines))
