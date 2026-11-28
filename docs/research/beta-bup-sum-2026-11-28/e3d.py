import json, math
from infer import *
S3=json.load(open(W+"e3-S.json"))
def horner(x,n=20,st_mid=True):
    s=Fr(1)
    for k in range(n-1):
        t=X(x*s)
        if st_mid: t=S(t)
        s=S(X(1+t))
    return s
def fwd(x,n=20):
    d=Fr(1);w=Fr(1)
    for k in range(n-1):
        d=S(X(d*x)); w=S(X(w+d))
    return w
rows=[]
for xh,sc in S3.items():
    z=f(xh)
    if z>=0.9 or len(sc)!=1: continue
    x=F(xh); ex=(1-x**20)/(1-x); se=F(sc[0]); u=Fr(2)**(math.frexp(float(se))[1]-53)
    rows.append((z,float(ex),float((se-ex)/u),float((horner(x)-ex)/u),float((horner(x,st_mid=False)-ex)/u),float((fwd(x)-ex)/u)))
rows.sort()
print("z S excel_err hornerSS_err hornerS_err fwd_err")
for r in rows:
    if 0.745<=r[0]<0.80: print("%.5f %.4f  %+.2f  %+.2f  %+.2f %+.2f %s"%(r+(("" if round(r[2]-r[3])==0 else "MISS"),)))
