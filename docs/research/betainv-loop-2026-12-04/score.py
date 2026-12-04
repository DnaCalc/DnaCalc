"""score.py <tag> [ENV=VAL..]: re-run engine on all_<tag>.json rows with env, compare with stored Excel answers."""
import json,sys,os,subprocess
W="/home/ubuntu/codex-runs/fbl2/w"; REPO="/home/ubuntu/projects/DnaCalc/DnaCalc-docs"
tag=sys.argv[1]; env=dict(os.environ); env.update(dict(a.split("=",1) for a in sys.argv[2:]))
rep=json.load(open(f"{W}/reply_{tag}.json")); A=json.load(open(f"{W}/all_{tag}.json")); func=rep.get("function") or json.load(open(f"{W}/frozen_{tag}.json"))["func"]
i="/tmp/fbl2/sc_in.txt"; o="/tmp/fbl2/sc_out.txt"
open(i,"w").write("".join(func+" "+" ".join(r)+"\n" for r,_,_ in A))
env.update(SCRATCH_IN=i,SCRATCH_OUT=o)
subprocess.run([REPO+"/target/debug/examples/fbl1_probe"],env=env,check=True,stderr=subprocess.DEVNULL)
def norm(s):
    if s.startswith("E:"):
        for c in ("Num","Div0","Value","NA"):
            if c.lower() in s.lower(): return "E:"+c
    return s
out=[norm(x) for x in open(o).read().split()]
ok=sum(a==e for a,(_,_,e) in zip(out,A)); print(tag,sys.argv[2:],ok,"/",len(A))
json.dump([(r,a,e) for a,(r,_,e) in zip(out,A)],open(f"/tmp/fbl2/sc_{tag}.json","w"))
if os.environ.get("SHOW"):
    for a,(r,_,e) in zip(out,A):
        if a!=e: print("  "," ".join(r),a,e)
