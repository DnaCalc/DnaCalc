import subprocess, sys, json, os, hashlib
sys.path.insert(0, "/home/ubuntu/projects/DnaCalc/DnaCalc-docs/tools/excel-service")
from client import Client, number, boolean
W="/home/ubuntu/codex-runs/fbl1/w"; REPO="/home/ubuntu/projects/DnaCalc/DnaCalc-docs"
tag=sys.argv[1]; regions=json.loads(sys.argv[2]); per=int(sys.argv[3]); D=sys.argv[4]; N=sys.argv[5] if len(sys.argv)>5 else "4030000000000000"
rows=[]
for i,(lo,hi) in enumerate(regions):
    out=subprocess.run([W+"/gen",str(lo),str(hi),str(per),D,"-1",str(1000+i+hash(tag)%1000)],capture_output=True,text=True).stdout
    for l in out.split("\n"):
        if l: rows.append(l.split())
def engine(nudge):
    open(W+"/in.txt","w").write("".join(f"BINOM.DIST 0000000000000000 {N} {r[0][1:] if False else format(int(r[0],16)^(1<<63),'016x')} F\n" for r in rows))
    env=dict(os.environ,SCRATCH_IN=W+"/in.txt",SCRATCH_OUT=W+"/out.txt"); 
    if nudge is not None: env["FBL_NUDGE"]=str(nudge)
    subprocess.run([REPO+"/target/debug/examples/fbl1_probe"],env=env,check=True)
    return open(W+"/out.txt").read().split()
preds={k:engine(k) for k in range(-3,4)}
frozen={"rows":rows,"preds":preds}
raw=json.dumps(frozen,sort_keys=True).encode(); open(f"{W}/frozen_{tag}.json","wb").write(raw)
print("frozen sha256",hashlib.sha256(raw).hexdigest()[:16])
q=[[number("0000000000000000"),number(N),number(format(int(r[0],16)^(1<<63),'016x')),boolean(False)] for r in rows]
rep=Client().ask_many([("BINOM.DIST",q)])[0]
json.dump(rep,open(f"{W}/reply_{tag}.json","w"))
res=[]
for i,r in enumerate(rows):
    ex=rep["rows"][i]["bits"]
    ks=[k for k in range(-3,4) if preds[k][i]==ex]
    so=int(r[7],16); sl=int(r[2],16)
    res.append(dict(u=r[0],v=r[1],delta=float(r[3]),tail=r[4],eo=float(r[5]),k=int(r[6]),ours=so-sl,excel=[so+k-sl for k in ks],amb=len(set(preds[k][i] for k in range(-1,2)))<3))
json.dump(res,open(f"{W}/res_{tag}.json","w"))
n=len(res); bad=sum(1 for x in res if x["excel"]!=[x["ours"]]); un=sum(1 for x in res if not x["excel"])
print(n,"rows; excel!=ours",bad,"unmatched",un)
