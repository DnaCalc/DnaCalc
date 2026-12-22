# lp.py: for each D2, the least extra slack (in ulp of h3) with which one cubic tail D3+D4 t+D5 t^2 satisfies every row
import numpy as np,sys
from scipy.optimize import linprog
for k in sys.argv[1:]:
    A=np.array([[float(v) for v in l.split()[1:4]] for l in open('h3.'+k)])
    t,lo,hi=A.T; noise=0.5+0.5*t/16+1/128+0.002   # half ulp of h3, of t*(half ulp of h4) and of the product
    V=np.stack([np.ones_like(t),t/0.125,(t/0.125)**2],1)
    # keep tight rows only: per small t-bin the extreme bounds
    b=(t*20000).astype(int); keep=set()
    for arr,s in((lo-noise,-1),(hi+noise,1)):
        o=np.lexsort((s*arr,b)); u=np.unique(b[o],return_index=True)[1]
        for i in u: keep.update(o[i:i+3].tolist())
    I=np.array(sorted(keep))
    while True:
        Au=np.block([[-V[I],-np.ones((len(I),1))],[V[I],-np.ones((len(I),1))]]); bu=np.r_[-(lo-noise)[I],(hi+noise)[I]]
        r=linprog([0,0,0,1],A_ub=Au,b_ub=bu,bounds=[(None,None)]*4,method='highs'); c=r.x[:3]; g=V@c
        viol=np.maximum(lo-noise-g,g-hi-noise); new=np.where(viol>r.x[3]+1e-7)[0]
        if len(new)==0: break
        I=np.unique(np.r_[I,new[np.argsort(-viol[new])][:4000]])
    print('D2',k,'least slack %.5f'%r.x[3],'D3 %.2f D4 %.1f D5 %.0f'%(c[0],c[1]*8*2**4,c[2]*64*2**9),'rows used',len(I),'violated at 0:',int((viol>0).sum()),flush=True)
