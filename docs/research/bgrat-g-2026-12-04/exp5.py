"""Generic fresh-row probe: exp5.py <tag> <FUNC> <rowsfile>; rows are hex/T/F args per line.
Engine (probe binary, FBL_FORM=1 = recurrence, env FORM0=1 also runs form 0) against Excel."""
import subprocess, sys, json, os, hashlib
sys.path.insert(0, "/home/ubuntu/projects/DnaCalc/DnaCalc-docs/tools/excel-service")
from client import Client, number, boolean
W="/home/ubuntu/codex-runs/fbl1/w"; REPO="/home/ubuntu/projects/DnaCalc/DnaCalc-docs"
tag,func,rowsfile=sys.argv[1:4]
rows=[l.split() for l in open(rowsfile) if l.strip()]
def engine(form):
    open(W+"/in.txt","w").write("".join(func+" "+" ".join(r)+"\n" for r in rows))
    env=dict(os.environ,SCRATCH_IN=W+"/in.txt",SCRATCH_OUT=W+"/out.txt",FBL_FORM=str(form))
    subprocess.run([os.environ.get("PROBE",REPO+"/target/debug/examples/fbl1_probe")],env=env,check=True)
    return open(W+"/out.txt").read().split()
p1=engine(1); p0=engine(0) if os.environ.get("FORM0") else None
raw=json.dumps({"rows":rows,"func":func,"pred":p1,"pred0":p0},sort_keys=True).encode(); open(f"{W}/frozen_{tag}.json","wb").write(raw)
print("frozen sha256",hashlib.sha256(raw).hexdigest()[:16],"rows",len(rows))
def tv(a): return boolean(a=="T") if a in ("T","F") else number(a)
rep=Client().ask_many([(func,[[tv(a) for a in r] for r in rows])])[0]
json.dump(rep,open(f"{W}/reply_{tag}.json","w"))
ex=[r.get("bits") or ("E:"+str(r.get("code") or r.get("type"))) for r in rep["rows"]]
print("engine",sum(a==b for a,b in zip(p1,ex)),"/",len(rows), ("  form0 %d"%sum(a==b for a,b in zip(p0,ex))) if p0 else "")
miss=[(r,a,e) for r,a,e in zip(rows,p1,ex) if a!=e]
json.dump(miss,open(f"{W}/miss_{tag}.json","w"))
for r,a,e in miss[:int(os.environ.get("SHOW","12"))]:
    try: d=int(a,16)-int(e,16)
    except Exception: d=None
    print("  miss"," ".join(r),"engine",a,"excel",e,"ulp",d)
