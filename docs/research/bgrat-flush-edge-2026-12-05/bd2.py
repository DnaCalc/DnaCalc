"""model delta at b-edges: exact arithmetic on stored doubles nu_d, lnx_d, z_d (variants)."""
import json,sys,math
from hp import *
DM=D(2)**-1022
def Xm(xh,ah,bh,var):
    xf=f(xh); af=f(ah); bf=f(bh)
    nu_f=af+0.5*((bf-0.5)-0.5); lnx_f=math.log(xf)  # libm log ~ correctly rounded mostly
    z_f=-nu_f*lnx_f
    a=D(af); b=D(bf)
    nu=D(nu_f) if var&1 else a+(b-1)/2
    lnx=D(lnx_f) if var&2 else D(xf).ln()
    z=D(z_f) if var&4 else -nu*lnx
    lu=-z+b*z.ln()-lgam(b)+lgam(a+b)-lgam(a)-b*nu.ln()
    T=S_terms(b,z,nu,lnx,K=12)
    return lu.exp()*abs(sum(T))
d=json.load(open(f"bedges_{sys.argv[1]}.json")); E=[e for e in d["edges"] if e["ok"]]
for var in (0,1,3,7,5,4,6):
    ok=0; mids=[]
    for e in E:
        hi=float((Xm(e["x"],e["a"],e["b_hi"],var)/DM-1)*D(2)**52); lo=float((Xm(e["x"],e["a"],e["b_lo"],var)/DM-1)*D(2)**52)
        ok+= lo<0<=hi; mids.append((lo+hi)/2)
    mids.sort(); print("var",var,"consistent",ok,"/",len(E),"mid min %.1f q25 %.1f med %.1f q75 %.1f max %.1f"%(mids[0],mids[len(mids)//4],mids[len(mids)//2],mids[3*len(mids)//4],mids[-1]))
