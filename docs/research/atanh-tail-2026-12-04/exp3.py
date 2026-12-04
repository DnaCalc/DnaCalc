"""Variant-separating probe. Input lines: u S_var0 ... S_var{n-1}; the last variant is the engine's FBL_FORM=1 model.
Asks BINOM.DIST(0, n, p, FALSE), maps the answer to S through engine nudges, scores each variant."""
import subprocess, sys, json, os, hashlib
sys.path.insert(0, "/home/ubuntu/projects/DnaCalc/DnaCalc-docs/tools/excel-service")
from client import Client, number, boolean
W="/home/ubuntu/codex-runs/fbl1/w"; REPO="/home/ubuntu/projects/DnaCalc/DnaCalc-docs"
tag=sys.argv[1]; src=sys.argv[2]; N=sys.argv[3] if len(sys.argv)>3 else "4030000000000000"
rows=[l.split() for l in open(src) if l.strip()]
us=[r[0] for r in rows]
def engine(nudge):
    open(W+"/in.txt","w").write("".join(f"BINOM.DIST 0000000000000000 {N} {format(int(u,16)^(1<<63),'016x')} F\n" for u in us))
    env=dict(os.environ,SCRATCH_IN=W+"/in.txt",SCRATCH_OUT=W+"/out.txt",FBL_FORM="1",FBL_NUDGE=str(nudge))
    subprocess.run([REPO+"/target/debug/examples/fbl1_probe"],env=env,check=True)
    return open(W+"/out.txt").read().split()
preds={k:engine(k) for k in range(-6,7)}
raw=json.dumps({"rows":rows,"preds":preds},sort_keys=True).encode(); open(f"{W}/frozen_{tag}.json","wb").write(raw)
print("frozen sha256",hashlib.sha256(raw).hexdigest()[:16])
q=[[number("0000000000000000"),number(N),number(format(int(u,16)^(1<<63),'016x')),boolean(False)] for u in us]
rep=Client().ask_many([("BINOM.DIST",q)])[0]
json.dump(rep,open(f"{W}/reply_{tag}.json","w"))
nv=len(rows[0])-1; score=[0]*nv; n=0; amb=0; none=0
with open(f"{W}/rows_{tag}.txt","w") as o:
    for i,r in enumerate(rows):
        ex=rep["rows"][i]["bits"]; base=int(r[-1],16)
        ks=[k for k in preds if preds[k][i]==ex]
        if len(ks)==0: none+=1; continue
        if len(ks)>1: amb+=1; continue
        se=format(base+ks[0],'016x'); n+=1
        o.write(f"{r[0]} {se}\n")
        for m in range(nv): score[m]+= r[1+m]==se
print("rows",len(rows),"usable",n,"ambiguous",amb,"unmatched",none)
for m in sorted(range(nv),key=lambda m:-score[m]): print("variant",m,score[m])
