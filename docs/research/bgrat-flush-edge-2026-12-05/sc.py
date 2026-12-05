"""sc.py ENV=VAL ... : score engine variant bit-for-bit on (a) Excel edge rows b_lo/b_hi, (b) fbl1 near-boundary sets."""
import sys, json, os
from eng import engine
envs=dict(kv.split("=",1) for kv in sys.argv[1:] if "=" in kv)
rows=[];exp=[]
for fn in ("edges_t0.json","edges_t1.json","edges_t2.json","edges_t3.json"):
    d=json.load(open(fn)); look={(p[0],p[1],b):r for p,b,r in d["log"]}
    for e in d["edges"]:
        if not e["ok"]: continue
        for k in ("b_lo","b_hi"):
            r=look.get((e["x"],e["a"],e[k]))
            if r: rows.append([e["x"],e["a"],e[k],"T"]); exp.append(r)
out=engine("BETA.DIST",rows,envs)
bad=[(r,o,e) for r,o,e in zip(rows,out,exp) if o!=e]
print(envs,"edge rows",len(rows)-len(bad),"/",len(rows),end="  ")
json.dump(bad,open("sc_bad.json","w"))
if "noarm" not in sys.argv:
  F1="/home/ubuntu/codex-runs/fbl1/w"
  for tag in ("bgt1","bgs1"):
    res=json.load(open(f"{F1}/res_{tag}.json"))
    out=engine("BETADIST",[r[:3] for r in res],envs)
    print(tag,sum(a==r[5] for a,r in zip(out,res)),"/",len(res),end="  ")
print()
