"""Mid-k rows on the engine's x87 backend: Horner over 0..kk-1 then forward chain-pow terms, kk = k-1 .. k+3."""
import json, os, subprocess
from collections import Counter
from lbt import *
d=json.load(open(W+"e17.json"))
keys=list(d)
inp=W+"ss.in"; outp=W+"ss.out"
open(inp,"w").write("\n".join("%s %s %s %d %s"%(d[i]["a"],d[i]["b"],d[i]["x"],d[i]["n"]," ".join(str(max(0,d[i]["k"]+dk)) for dk in (-1,0,1,2,3))) for i in keys)+"\n")
if os.path.exists(outp): os.remove(outp)
r=subprocess.run([W+"run2.sh","lb1_sum_split",inp,outp],capture_output=True,text=True)
if not os.path.exists(outp): raise RuntimeError(r.stdout+r.stderr)
M=[l.split() for l in open(outp)]
res=Counter()
for i,row in zip(keys,M):
    for dk,v in zip((-1,0,1,2,3),row):
        if v in d[i]["S"]: res["Horner terms 0..k%+d, forward after"%(dk-1)]+=1
    if row[2] not in d[i]["S"]:
        r_=d[i]; print("miss n=%d k=%d a=%s b=%s x=%.4f excel-model %s"%(r_["n"],r_["k"],f(r_["a"]),f(r_["b"]),f(r_["x"]),[int(s,16)-int(row[2],16) for s in r_["S"]]))
print(len(keys),dict(res))
