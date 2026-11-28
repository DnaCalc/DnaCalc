import json, math
from lbt import *
from fractions import Fraction as Fr
rows=json.load(open(W+"e1-S.json"))
A=Fr(12.5);B=Fr(0.5)
def strue(a,b,x,n=20):
    c=Fr(1);p=Fr(1);s=Fr(1)
    for m in range(1,n):
        c*= (a+b+m-1)/(a+1+m-1); p*=x; s+=c*p
    return s
pts=[]
for z,sc,so in rows:
    x=F(z); st=strue(A,B,x)
    lo=min(F(c) for c in sc); hi=max(F(c) for c in sc)
    u=2.0**(math.frexp(float(lo))[1]-53)
    pts.append((float(x),float(st),float(lo-st),float(hi-st),u,len(sc)))
pts.sort()
import statistics as S_
# fine bins of z
nb=26
for i in range(nb):
    lo=0.70+i*0.01; hi=lo+0.01
    sub=[p for p in pts if lo<=p[0]<hi and p[5]==1]
    if not sub: continue
    e=[p[2] for p in sub]
    print("z %.2f n %3d S %.3f ulp %.2e  mean abs err %+.2e  sd %.2e  mean/ulp %+.3f sd/ulp %.3f  min/ulp %+.2f max/ulp %+.2f"%(lo,len(sub),S_.mean(p[1] for p in sub),sub[0][4],S_.mean(e),S_.pstdev(e),S_.mean(e)/sub[0][4],S_.pstdev(e)/sub[0][4],min(e)/sub[0][4],max(e)/sub[0][4]))
