import json, math
from collections import Counter
from infer import *
S6=json.load(open(W+"e6-S.json"))
U=Fr(2)**-50
stat=Counter(); ex=[]
for xh,sc in S6.items():
    if len(sc)!=1: continue
    x=F(xh)
    s=Fr(1); ties=0; lasttie=None; path=[]
    for k in range(19):
        t=S(X(x*s)); e=1+t; s2=S(X(e))
        tie = (s2!=e)
        if tie: ties+=1
        path.append((t,tie,s2>e if tie else None))
        s=s2
    if not (4<=s<5): continue
    exact=(1-x**20)/(1-x)
    d=(F(sc[0])-s)/U   # excel - SS in ulps
    final_tie=path[-1][1]
    stat[(int(d),final_tie)]+=1
    ex.append((float(x),int(d),ties,final_tie,path[-1][2],float((s-exact)/U),float((F(sc[0])-exact)/U)))
print(sorted(stat.items(),key=str))
# relation between d and number of ties / direction of last tie rounding
c2=Counter((e[1],e[3],e[4]) for e in ex)
print(sorted(c2.items(),key=str))
for e in ex[:40]: print("x %.6f d %+d ties %2d final_tie %s up %s  SSerr %+.2f excelerr %+.2f"%e)
