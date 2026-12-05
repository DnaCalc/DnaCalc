"""edge2.py <tag>: exact delta = (b_hi*exp(-z)*|S|/DBL_MIN - 1)*2^52 at each bisected edge (exact x, exact ln)."""
from decimal import Decimal as D, getcontext
import struct, json, sys
getcontext().prec=70
def f(h): return struct.unpack('>d',bytes.fromhex(h))[0]
DMIN=D(2)**-1022
def S_of(b,z,nu,lnx,K=14,parts=False):
    v=D(1)/(4*nu*nu); t2=lnx*lnx/4
    j=D(0); t=D(1); cn=D(1); n2=D(0); c=[0]*31; d=[0]*31; s_no=D(0); terms=[]
    for k in range(1,K+1):
        bp=b+n2
        j=(bp*(bp+1)*j+(z+bp+1)*t)*v
        n2+=2; t*=t2; cn=cn/(n2*(n2+1)); c[k]=cn
        s=D(0); coef=b-k
        for i in range(1,k):
            s+=coef*c[i]*d[k-i]; coef+=b
        d[k]=(b-1)*cn+s/k
        s_no+=d[k]*j; terms.append(d[k]*j)
    return (s_no,terms) if parts else s_no
def delta(xh,ah,bh):
    b=D(f(bh)); a=D(f(ah))+20; x=D(f(xh))
    nu=a+(b-1)/2; lnx=x.ln(); z=-nu*lnx
    u=b*(-z).exp()
    return float((abs(u*S_of(b,z,nu,lnx))/DMIN-1)*D(2)**52), float(z), float(nu)
if __name__=="__main__":
    d=json.load(open(f"edges_{sys.argv[1]}.json"))
    for e in d["edges"]:
        dl,z,nu=delta(e["x"],e["a"],e["b_hi"])
        bl=int(e["b_hi"],16)
        ulp=2.0**52/((bl&((1<<52)-1))+2**52)*2**0   # one ulp of b in 2^-52 relative units
        print(e["x"],e["a"],"x=%.17g a=%.6g z=%.5f nu=%.4f delta_hi=%9.2f (ulp_b=%.2f units)"%(f(e["x"]),f(e["a"]),z,nu,dl,ulp))
