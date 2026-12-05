import json,sys,math
from hp import *
import numpy as np
DM=D(2)**-1022; U=D(2)**52
def rn(v): return D(float(v))
d=json.load(open(f"bedges_{sys.argv[1]}.json")); E=[e for e in d["edges"] if e["ok"]]
rows=[];eta=[];names=None
for e in E:
    res={}
    for key in ("b_lo","b_hi"):
        xf=f(e["x"]); af=f(e["a"]); bf=f(e[key])
        nu_f=af+0.5*((bf-0.5)-0.5); lnx_f=math.log(xf); z_f=-nu_f*lnx_f
        a=D(af); b=D(bf); nu=D(nu_f); lnx=D(lnx_f); z=D(z_f)
        lz=z.ln(); lgb=lgam(b); alg=lgam(a)-lgam(a+b); lnu=nu.ln(); la=a.ln()
        lu=-z+b*lz-lgb-alg-b*lnu
        S=abs(sum(S_terms(b,z,nu,lnx,K=12)))
        res[key]=float(((lu.exp()*S)/DM-1)*U)
        if key=="b_hi":
            R={}
            R["lnz*b"]=(rn(lz)-lz)*b
            R["st(b*lnz)"]=rn(b*rn(lz))-b*rn(lz)
            R["lgb"]=-(rn(lgb)-lgb)
            R["algdiv"]=-(rn(alg)-alg)
            R["lnnu*b"]=-(rn(lnu)-lnu)*b
            R["st(b*lnnu)"]=-(rn(b*rn(lnu))-b*rn(lnu))
            R["lgab"]=(rn(lgam(a+b))-lgam(a+b))
            R["lga"]=-(rn(lgam(a))-lgam(a))
            R["lna*b"]=(rn(la)-la)*b
            R["st(b*lna)"]=rn(b*rn(la))-b*rn(la)
            R["st(S)"]=(rn(S)-S)/S
            R["st(blnz-lgb)"]=rn(b*lz-lgb)-(b*lz-lgb)
            R["st(lnB)"]=-(rn(lgb+alg)-(lgb+alg))
            R["st(U)"]=-(rn(alg+b*lnu)-(alg+b*lnu))
            R["st(blnz-z)"]=rn(b*lz-z)-(b*lz-z)
            R["st(z/nu ln)*b"]=(rn((z/nu).ln())-(z/nu).ln())*b
            names=list(R); rows.append([float(R[k]*U) for k in names])
    eta.append(-(res["b_lo"]+res["b_hi"])/2)
A=np.array(rows); y=np.array(eta)
print("eta sd %.2f"%y.std())
for k,n in enumerate(names):
    c=np.corrcoef(A[:,k],y)[0,1]; print("%-16s sd %.2f corr %+.3f"%(n,A[:,k].std(),c))
np.save("reg_A.npy",A); np.save("reg_y.npy",y); json.dump(names,open("reg_names.json","w"))
