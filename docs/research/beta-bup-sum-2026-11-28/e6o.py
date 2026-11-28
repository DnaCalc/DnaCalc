import json, math
from collections import Counter
from infer import *
S6=json.load(open(W+"e6-S.json"))
def stepA(xx,s): return S(X(1+S(X(xx*s))))
def stepE(xx,s): return S(X(1+X(xx*s)))
fix=Counter(); nfix=Counter(); details=[]
for xh,sc in list(S6.items()):
    if len(sc)!=1: continue
    xx=F(xh); target=F(sc[0])
    traj=[Fr(1)]
    for k in range(18): traj.append(stepA(xx,traj[-1]))
    if stepE(xx,traj[-1])==target: continue
    sols=[]
    for j in range(1,19):          # perturb s_j
        for d in (-1,1):
            s=traj[j]; ulp=Fr(2)**(math.frexp(float(s))[1]-53)
            s=s+d*ulp
            for k in range(j,18): s=stepA(xx,s)
            if stepE(xx,s)==target: sols.append((j,d))
    nfix[len(sols)]+=1
    for j,d in sols: fix[j]+=1
    if len(details)<25: details.append((float(xx),sols,[float(t) for t in traj[1:6]]))
print("rows needing fix: #solutions dist",sorted(nfix.items()))
print("which step's ±1 fixes:",sorted(fix.items()))
for d in details: print(d)
