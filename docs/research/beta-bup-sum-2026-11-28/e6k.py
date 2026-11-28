import json, math
from collections import Counter
from infer import *
S6=json.load(open(W+"e6-S.json"))
def stepA(xx,s): return S(X(1+S(X(xx*s))))
def stepE(xx,s): return S(X(1+X(xx*s)))
pat=Counter(); nsol=Counter(); tot=0
examples=[]
for xh,sc in list(S6.items()):
    if len(sc)!=1: continue
    xx=F(xh); target=F(sc[0])
    # enumerate all reachable states with choice strings (dedupe by state)
    states={Fr(1):[""]}
    for k in range(19):
        new={}
        for s,chs in states.items():
            a=stepA(xx,s); e=stepE(xx,s)
            if a==e:
                new.setdefault(a,[]).extend(c+"." for c in chs[:4])
            else:
                new.setdefault(a,[]).extend(c+"A" for c in chs[:4])
                new.setdefault(e,[]).extend(c+"E" for c in chs[:4])
        states=new
    tot+=1
    sols=states.get(target,[])
    nsol[min(len(sols),3)]+=1
    if sols:
        # canonical: prefer solution with fewest E
        best=min(sols,key=lambda c:c.count("E"))
        pat[best.count("E")]+=1
        if len(examples)<60 and "E" in best[:-1]: examples.append((float(xx),best,len(sols)))
print("rows",tot,"solutions found (0,1,2,3+):",sorted(nsol.items()))
print("min #E in solution:",sorted(pat.items()))
for e in examples: print("%.6f %s %d"%e)
