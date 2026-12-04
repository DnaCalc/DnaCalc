"""Ask Excel BETADIST on near-boundary bgrat rows; tabulate flips by delta. bg_ask.py <tag> <tiesfile...>"""
import sys, json, os, hashlib, collections
sys.path.insert(0, "/home/ubuntu/projects/DnaCalc/DnaCalc-docs/tools/excel-service")
from client import Client, number
W="/home/ubuntu/codex-runs/fbl1/w"
tag=sys.argv[1]; rows=[]
for fn in sys.argv[2:]: rows+=[l.split() for l in open(fn) if l.strip()]
raw=json.dumps(rows).encode(); open(f"{W}/frozen_{tag}.json","wb").write(raw)
print("frozen sha256",hashlib.sha256(raw).hexdigest()[:16],"rows",len(rows))
rp=f"{W}/reply_{tag}.json"
if os.path.exists(rp): rep=json.load(open(rp))
else:
    rep=Client().ask_many([("BETADIST",[[number(a) for a in r[:3]] for r in rows])])[0]; json.dump(rep,open(rp,"w"))
t=collections.defaultdict(lambda:[0,0,0]); out=[]
for r,e in zip(rows,rep["rows"]):
    d=int(r[3]); base=int(r[4],16); ex=int(e["bits"],16)
    lab = 0 if ex==base else (1 if (ex-base)*(1 if d>0 else -1)==1 else 2)   # 1 = flipped toward delta side, 2 = other
    t[d][lab]+=1; out.append(r+[e["bits"],lab])
json.dump(out,open(f"{W}/res_{tag}.json","w"))
print("delta: same flipped other")
for d in sorted(t): print(f"{d:4d}: {t[d][0]:4d} {t[d][1]:4d} {t[d][2]:3d}")
