from decimal import Decimal as D, getcontext
import struct
getcontext().prec=60
PI=D("3.14159265358979323846264338327950288419716939937510582097494459")
def f(h): return struct.unpack('>d',bytes.fromhex(h))[0]
B2=[D(1)/6,D(-1)/30,D(1)/42,D(-1)/30,D(5)/66,D(-691)/2730,D(7)/6,D(-3617)/510,D(43867)/798,D(-174611)/330,D(854513)/138]
def lgam(x):
    x=D(x); sh=D(0)
    while x<60: sh+=x.ln(); x+=1
    s=(x-D("0.5"))*x.ln()-x+(2*PI).ln()/2
    for k,b in enumerate(B2,1): s+=b/(2*k*(2*k-1)*x**(2*k-1))
    return s-sh
def RN(v):  # Decimal -> nearest double as Decimal
    return D(float(v))
def S_terms(b,z,nu,lnx,K=30,j0=None):
    v=D(1)/(4*nu*nu); t2=lnx*lnx/4
    j=D(0) if j0 is None else j0; t=D(1); cn=D(1); n2=D(0); c=[0]*(K+1); d=[0]*(K+1); out=[]
    for k in range(1,K+1):
        bp=b+n2
        j=(bp*(bp+1)*j+(z+bp+1)*t)*v
        n2+=2; t*=t2; cn=cn/(n2*(n2+1)); c[k]=cn
        s=D(0); coef=b-k
        for i in range(1,k):
            s+=coef*c[i]*d[k-i]; coef+=b
        d[k]=(b-1)*cn+s/k
        out.append(d[k]*j)
    return out
