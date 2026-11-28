import json, math
from lbt import *
from fractions import Fraction as Fr
rows=json.load(open(W+"e1-S.json"))
A=12.5;B=0.5
def feats(x,n=20):
    c=1.0;p=1.0;s=1.0;sp=0.0;cs=[1.0]
    for m in range(1,n):
        c*=(A+B+m-1)/(A+1+m-1); p*=x; s+=c*p; sp+=m*c*p; cs.append(c)
    c20=c*(A+B+n-1)/(A+1+n-1)
    return dict(S=s,Sm1=s-1,xSp=sp,last=c*p,t20=c20*p*x,S2=s*s,one=1.0,Slog=s*math.log(s), x20=x**20, inv=1/(1-x), inv2=1/(1-x)**2, n_terms=n)
def strue(a,b,x,n=20):
    c=Fr(1);p=Fr(1);s=Fr(1)
    for m in range(1,n):
        c*= (a+b+m-1)/(a+1+m-1); p*=x; s+=c*p
    return s
data=[]
for z,sc,so in rows:
    x=F(z); st=strue(Fr(A),Fr(B),x)
    mid=(min(F(c) for c in sc)+max(F(c) for c in sc))/2
    u=2.0**(math.frexp(float(mid))[1]-53)
    data.append((float(x),float(mid-st),u))
for name in ["one","S","Sm1","xSp","last","t20","S2","Slog","x20","inv","inv2"]:
    # weighted LS: minimize sum ((e - k g)/u)^2
    num=den=0
    for x,e,u in data:
        g=feats(x)[name]; num+=e*g/u/u; den+=g*g/u/u
    k=num/den
    rss=sum(((e-k*feats(x)[name])/u)**2 for x,e,u in data)/len(data)
    print("%-6s k=%.3e  resid rms (ulp) %.4f"%(name,k,math.sqrt(rss)))
print("baseline rms (ulp)",math.sqrt(sum((e/u)**2 for x,e,u in data)/len(data)))
# mean in ulp units = const?
print("mean e/u",sum(e/u for x,e,u in data)/len(data))
