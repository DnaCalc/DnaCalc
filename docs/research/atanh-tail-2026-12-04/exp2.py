"""Stop-rule probe: rows where dropping the last accepted term changes S. Ask BINOM.DIST(0,16,p,FALSE)."""
import subprocess, sys, json, os, hashlib
sys.path.insert(0, "/home/ubuntu/projects/DnaCalc/DnaCalc-docs/tools/excel-service")
from client import Client, number, boolean
W="/home/ubuntu/codex-runs/fbl1/w"; REPO="/home/ubuntu/projects/DnaCalc/DnaCalc-docs"
tag=sys.argv[1]; src=sys.argv[2]; limit=int(sys.argv[3]); N="4030000000000000"
rows=[]
for l in open(src):
    p=l.split()
    if p[1]!=p[2]: rows.append(l.strip())
rows=rows[:limit]
us=[r.split()[0] for r in rows]
def engine(nudge):
    open(W+"/in.txt","w").write("".join(f"BINOM.DIST 0000000000000000 {N} {format(int(u,16)^(1<<63),'016x')} F\n" for u in us))
    env=dict(os.environ,SCRATCH_IN=W+"/in.txt",SCRATCH_OUT=W+"/out.txt",FBL_FORM="1",FBL_NUDGE=str(nudge))
    subprocess.run([REPO+"/target/debug/examples/fbl1_probe"],env=env,check=True)
    return open(W+"/out.txt").read().split()
preds={k:engine(k) for k in range(-12,4)}
raw=json.dumps({"rows":rows,"preds":preds},sort_keys=True).encode(); open(f"{W}/frozen_{tag}.json","wb").write(raw)
print("frozen sha256",hashlib.sha256(raw).hexdigest()[:16])
q=[[number("0000000000000000"),number(N),number(format(int(u,16)^(1<<63),'016x')),boolean(False)] for u in us]
rep=Client().ask_many([("BINOM.DIST",q)])[0]
json.dump(rep,open(f"{W}/reply_{tag}.json","w"))
out=[];c={"full":0,"drop1":0,"drop2":0,"other":0,"amb":0}
for i,r in enumerate(rows):
    p=r.split(); sfull=int(p[1],16); ex=rep["rows"][i]["bits"]
    ks=[k for k in preds if preds[k][i]==ex]
    se=[format(sfull+k,'016x') for k in ks]
    if len(se)!=1: c["amb"]+=1; lab="amb"
    elif se[0]==p[1]: lab="full"
    elif se[0]==p[2]: lab="drop1"
    elif se[0]==p[3]: lab="drop2"
    else: lab="other"
    if lab!="amb": c[lab]+=1
    out.append(dict(row=r,excel_S=se,label=lab,excel=ex,pred_full=preds[0][i]))
json.dump(out,open(f"{W}/res_{tag}.json","w"))
print(len(rows),c)
