import json, itertools
from infer import *
rows=json.load(open(W+"e1-S.json"))[:500]
A=Fr(12.5);B=Fr(0.5)
def coefs(a,b,model,n=20):
    apb=S(X(a+b)); ap1=S(X(a+1)); c=Fr(1); out=[Fr(1)]
    for m in range(1,n):
        k=m-1
        num=apb+k; den=ap1+k
        if model=="C1": c=S(X(c*S(X(num/den))))
        elif model=="C2": c=S(X(c*X(num/den)))
        elif model=="C3": c=X(c*S(X(num/den)))
        elif model=="C5": c=S(X(S(X(c*num))/den))
        elif model=="C6": c=S(X(X(c*num)/den))
        elif model=="C7": c=X(X(c*num)/den)
        out.append(c)
    return out
def phorner(cf,x,st_t,st_s):
    s=cf[-1]
    for m in range(len(cf)-2,-1,-1):
        t=X(x*s)
        if st_t: t=S(t)
        s=X(cf[m]+t)
        if st_s: s=S(s)
    return H(s)
for model in ["C1","C2","C3","C5","C6","C7"]:
    cf=coefs(A,B,model)
    for st_t,st_s in itertools.product([0,1],repeat=2):
        ok=sum(1 for z,sc,so in rows if phorner(cf,F(z),st_t,st_s) in sc)
        print(model,"t",st_t,"s",st_s,ok,"of",len(rows))
