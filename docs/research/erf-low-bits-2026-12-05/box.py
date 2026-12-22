# box.py: the ranges of D3,D4,D5 (ulps from the committed table) allowed at slack 0, over the rows that matter
import numpy as np
from scipy.optimize import linprog
A=np.array([[float(v) for v in l.split()[1:4]] for l in open('h3.0')]); t,lo,hi=A.T; noise=0.5+0.5*t/16+1/128+0.002
V=np.stack([np.ones_like(t),t/0.125,(t/0.125)**2],1); sc=np.array([1,128,32768.])
def solve(cost,fix=None):
    b=(t*2000).astype(int); keep=[]
    for arr,s in((lo-noise,-1),(hi+noise,1)):
        o=np.lexsort((s*arr,b)); u=np.unique(b[o],return_index=True)[1]; keep+=o[u].tolist()
    I=np.unique(keep)
    while True:
        eq={} if fix is None else dict(A_eq=[[1,0,0]],b_eq=[fix])
        r=linprog(cost,A_ub=np.block([[-V[I]],[V[I]]]),b_ub=np.r_[-(lo-noise)[I],(hi+noise)[I]],bounds=[(-1e4,1e4)]*3,method='highs',**eq)
        if r.x is None: return None
        g=V@r.x; viol=np.maximum(lo-noise-g,g-hi-noise); new=np.where(viol>1e-7)[0]
        if len(new)==0: return r.x*sc
        I=np.unique(np.r_[I,new[np.argsort(-viol[new])][:500]])
for f in (None,-1,0,1):
    out=[]
    for j in range(3):
        for s in(1,-1):
            c=np.zeros(3); c[j]=s; x=solve(c,f); out.append(None if x is None else round(float(x[j]),1))
    print('D3',f,'ranges D3/D4/D5:',out,flush=True)
