"""E16 rows: bup calls per row (a, b, x, y, n) and the unified result, by index of the largest term."""
import json, os, sys, math
from collections import Counter, defaultdict
from lbt import *
import e16
rows=e16.rows
ex=json.load(open(W+"e16-excel.json"))["ans"]; now=json.load(open(W+"e16-now.json"))
out=rust(["callx %s %s"%(fn," ".join(args)) for _,fn,args in rows],"e16x")
json.dump(out,open(W+"e16-x.json","w"))
tab=defaultdict(Counter)
for (g,fn,args),e,x,o in zip(rows,ex,now,out):
    y=o[0]; rec=[f(v) for v in o[1:]]
    calls=[rec[i:i+6] for i in range(0,len(rec),6)]
    big=[c for c in calls if c[1]>1.0]
    if not big: continue
    a,b_,xx,yy,n,first=big[0]
    r=(b_-1)*xx/yy-a if yy>1e-4 else 1e9
    k=0 if r<1 else int(min(n-1,r))
    xy1 = (xx+yy==1.0)
    key=("k=0" if k==0 else "k=n-1" if k==n-1 else "0<k<n-1", "x+y=1" if xy1 else "x+y!=1")
    tab[key]["n"]+=1; tab[key]["uni ok"]+=(y==e); tab[key]["old ok"]+=(x==e); tab[key]["lost"]+=(x==e and y!=e); tab[key]["gained"]+=(x!=e and y==e)
for k in sorted(tab): print(k,dict(tab[k]))
