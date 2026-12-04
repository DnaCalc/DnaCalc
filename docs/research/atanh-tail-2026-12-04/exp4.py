"""Direct end-to-end probe: a function template over separating u values; engine form 0 and 1 against Excel.
usage: exp4.py <tag> <ufile> <FUNC> <argtemplate with U for the u hex, e.g. 'U 4008000000000000 bff0000000000000 0000000000000000 0000000000000000'>"""
import subprocess, sys, json, os, hashlib
sys.path.insert(0, "/home/ubuntu/projects/DnaCalc/DnaCalc-docs/tools/excel-service")
from client import Client, number, boolean
W="/home/ubuntu/codex-runs/fbl1/w"; REPO="/home/ubuntu/projects/DnaCalc/DnaCalc-docs"
tag,ufile,func,tmpl=sys.argv[1:5]
neg = len(sys.argv)>5 and sys.argv[5]=="neg"   # pass -u
us=[l.split()[0] for l in open(ufile) if l.strip()]
if neg: us=[format(int(u,16)^(1<<63),'016x') for u in us]
def args(u): return [u if a=="U" else a for a in tmpl.split()]
def engine(form):
    open(W+"/in.txt","w").write("".join(func+" "+" ".join(args(u))+"\n" for u in us))
    env=dict(os.environ,SCRATCH_IN=W+"/in.txt",SCRATCH_OUT=W+"/out.txt",FBL_FORM=str(form))
    subprocess.run([REPO+"/target/debug/examples/fbl1_probe"],env=env,check=True)
    return open(W+"/out.txt").read().split()
p0=engine(0); p1=engine(1)
raw=json.dumps({"us":us,"func":func,"tmpl":tmpl,"form0":p0,"form1":p1},sort_keys=True).encode(); open(f"{W}/frozen_{tag}.json","wb").write(raw)
print("frozen sha256",hashlib.sha256(raw).hexdigest()[:16], "rows",len(us),"forms differ on",sum(a!=b for a,b in zip(p0,p1)))
def tv(a): return boolean(a=="T") if a in ("T","F") else number(a)
q=[[tv(a) for a in args(u)] for u in us]
rep=Client().ask_many([(func,q)])[0]
json.dump(rep,open(f"{W}/reply_{tag}.json","w"))
ex=[r.get("bits") for r in rep["rows"]]
print("form0 (master)",sum(a==b for a,b in zip(p0,ex)),"/",len(us)," form1 (recurrence)",sum(a==b for a,b in zip(p1,ex)),"/",len(us))
for u,a,b,e in zip(us,p0,p1,ex):
    if b!=e: print("  miss u",u,"form1",b,"excel",e,"form0",a)
