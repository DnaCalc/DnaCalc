"""rescore.py <tag> [ENV=VAL ...]: re-run the engine probe on a stored probe (frozen_<tag>.json + reply_<tag>.json) under env settings."""
import subprocess, sys, json, os
W="/home/ubuntu/codex-runs/fbl1/w"; REPO="/home/ubuntu/projects/DnaCalc/DnaCalc-docs"
tag=sys.argv[1]; envs=dict(kv.split("=",1) for kv in sys.argv[2:])
fz=json.load(open(f"{W}/frozen_{tag}.json")); rep=json.load(open(f"{W}/reply_{tag}.json"))
rows=fz["rows"]; func=fz["func"]
open(W+"/in2.txt","w").write("".join(func+" "+" ".join(r)+"\n" for r in rows))
env=dict(os.environ,SCRATCH_IN=W+"/in2.txt",SCRATCH_OUT=W+"/out2.txt",**envs)
subprocess.run([REPO+"/target/debug/examples/fbl1_probe"],env=env,check=True)
out=open(W+"/out2.txt").read().split()
ex=[r.get("bits") for r in rep["rows"]]
ok=sum(a==b for a,b in zip(out,ex))
base=fz["pred"]; gain=sum(1 for a,b,c in zip(out,ex,base) if a==b and c!=b); loss=sum(1 for a,b,c in zip(out,ex,base) if a!=b and c==b)
print(tag,envs,ok,"/",len(rows),"gain",gain,"loss",loss)
