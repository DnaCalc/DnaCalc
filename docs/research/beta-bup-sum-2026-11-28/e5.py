import json, math, statistics as S_
from infer import *
rows=json.load(open(W+"e1-S.json"))
A=Fr(12.5);B=Fr(0.5)
def coefs(a,b,model,n=20):
    apb=S(X(a+b)); ap1=S(X(a+1)); c=Fr(1); out=[Fr(1)]
    for m in range(1,n):
        k=m-1
        num=apb+k; den=ap1+k
        if model=="C0": c=c*num/den
        elif model=="C1": c=S(X(c*S(X(num/den))))
        elif model=="C2": c=S(X(c*X(num/den)))
        elif model=="C3": c=X(c*S(X(num/den)))
        elif model=="C4": # product of stored ratios, exact product
            c=c*S(X(num/den))
        elif model=="C5": # c = st(c*num)/den  stored
            c=S(X(S(X(c*num))/den))
        elif model=="C6": c=S(X(X(c*num)/den))
        out.append(c)
    return out
models=["C0","C1","C2","C3","C4","C5","C6"]
cf={m:coefs(A,B,m) for m in models}
for m in models:
    print(m,"c19 rel err %.3e"%float((cf[m][19]-cf["C0"][19])/cf["C0"][19]))
res={m:[] for m in models}
for z,sc,so in rows:
    if len(sc)!=1: continue
    x=F(z); se=F(sc[0]); u=Fr(2)**(math.frexp(float(se))[1]-53)
    pw=[x**m for m in range(20)]
    for m in models:
        s=sum(c*p for c,p in zip(cf[m],pw))
        res[m].append((float(x),float((se-s)/u)))
for m in models:
    e=[r[1] for r in res[m]]
    hi=[r[1] for r in res[m] if r[0]>0.9]; lo=[r[1] for r in res[m] if r[0]<0.8]
    print(m,"n",len(e),"mean %+.3f sd %.3f | z<.8 mean %+.3f sd %.3f | z>.9 mean %+.3f sd %.3f"%(S_.mean(e),S_.pstdev(e),S_.mean(lo),S_.pstdev(lo),S_.mean(hi),S_.pstdev(hi)))
