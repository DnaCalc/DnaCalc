"""Mid-k rows (0 < k < n-1) of E16: read Excel's S back by offsetting the engine's S; save (a,b,x,y,n,first,S-set)."""
import json, os, sys, math
from collections import Counter, defaultdict
from lbt import *
import e16
rows=e16.rows
ex=json.load(open(W+"e16-excel.json"))["ans"]
out=json.load(open(W+"e16-x.json"))
sel=[]
for i,((g,fn,args),e,o) in enumerate(zip(rows,ex,out)):
    rec=[f(v) for v in o[1:]]
    calls=[rec[j:j+6] for j in range(0,len(rec),6)]
    big=[c for c in calls if c[1]>1.0]
    if not big: continue
    a,b_,xx,yy,n,first=big[0]
    r=(b_-1)*xx/yy-a if yy>1e-4 else 1e9
    k=0 if r<1 else int(min(n-1,r))
    if 0<k<n-1: sel.append((i,k))
print("mid-k rows",len(sel))
res={}
for off in range(-8,9):
    os.environ["LB1_S_OFFSET"]=str(off)
    o=rust(["callx %s %s"%(rows[i][1]," ".join(rows[i][2])) for i,_ in sel],"e17")
    for (i,k),r in zip(sel,o):
        if r[0]==ex[i]:
            rec=r[1:]
            # layout per bup call with n>=2: a b x y n first S ; take the first with b>1
            calls=[rec[j:j+7] for j in range(0,len(rec),7)]
            big=[c for c in calls if f(c[1])>1.0][0]
            res.setdefault(i,{"k":k,"a":big[0],"b":big[1],"x":big[2],"y":big[3],"n":int(f(big[4])),"first":big[5],"S":[]})["S"].append(big[6])
os.environ.pop("LB1_S_OFFSET")
json.dump(res,open(W+"e17.json","w"))
print("rows with an S candidate:",len(res),"of",len(sel),"; candidates per row:",Counter(len(v["S"]) for v in res.values()))
