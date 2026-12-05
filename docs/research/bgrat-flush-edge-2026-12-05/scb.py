import sys, json
from eng import engine
envs=dict(kv.split("=",1) for kv in sys.argv[2:] if "=" in kv)
rows=[];exp=[]
for tag in sys.argv[1].split(","):
    d=json.load(open(f"bedges_{tag}.json")); look={(x,a,b):r for x,a,b,r in d["log"]}
    for e in d["edges"]:
        if not e["ok"]: continue
        for k in ("b_lo","b_hi"):
            r=look.get((e["x"],e["a"],e[k]))
            if r: rows.append([e["x"],e["a"],e[k],"T"]); exp.append(r)
out=engine("BETA.DIST",rows,envs)
Z="0000000000000000"
bad=[(r,o,e) for r,o,e in zip(rows,out,exp) if o!=e]
print(envs,"b-edge rows",len(rows)-len(bad),"/",len(rows), "wrong side",sum((o==Z)!=(e==Z) for r,o,e in bad))
json.dump(bad,open("scb_bad.json","w"))
