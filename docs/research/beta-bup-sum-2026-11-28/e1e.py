import json, math
from collections import Counter
from lbt import *
from fractions import Fraction as Fr
rows=json.load(open(W+"e1-S.json"))
A=Fr(12.5);B=Fr(0.5)
def strue(a,b,x,n=20):
    c=Fr(1);p=Fr(1);s=Fr(1)
    for m in range(1,n):
        c*= (a+b+m-1)/(a+1+m-1); p*=x; s+=c*p
    return s
errs=[]
for z,sc,so in rows:
    if len(sc)!=1: continue
    x=F(z); st=strue(A,B,x); se=F(sc[0])
    u=Fr(2)**(math.frexp(float(se))[1]-53)
    errs.append((float(x),float((se-st)/u), float((F(so)-st)/u)))
import statistics as st_
e=[r[1] for r in errs]
print("n",len(e),"mean",st_.mean(e),"sd",st_.pstdev(e),"min",min(e),"max",max(e))
h=Counter(round(v*2)/2 for v in e)
for k in sorted(h): print(k,h[k])
# by z bin
for lo in [0.70,0.75,0.80,0.85,0.90,0.93]:
    hi=lo+0.05 if lo<0.9 else (0.93 if lo==0.9 else 0.96)
    sub=[r[1] for r in errs if lo<=r[0]<hi]
    print(lo,hi,len(sub),"mean %.3f sd %.3f"%(st_.mean(sub),st_.pstdev(sub)), "exact-rounded frac %.3f"%(sum(1 for v in sub if abs(v)<=0.5)/len(sub)))
json.dump(errs,open(W+"e1e.json","w"))
