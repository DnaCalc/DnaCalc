"""Recompute delta (nudge distance to the rounding boundary) and flip labels for an asked row set under a candidate env.
bg_redelta.py <tag> <newtag> K ENV=VAL ..."""
import json,os,subprocess,sys
W="/home/ubuntu/codex-runs/fbl1/w"; PROBE="/home/ubuntu/projects/DnaCalc/DnaCalc-docs/target/debug/examples/fbl1_probe"
tag,newtag,K=sys.argv[1],sys.argv[2],int(sys.argv[3]); envs=dict(kv.split("=") for kv in sys.argv[4:])
res=json.load(open(f"{W}/res_{tag}.json")); rows=[r[:3] for r in res]; ex=[r[5] for r in res]
def run(rs,k):
    open(W+"/in3.txt","w").write("".join("BETADIST "+" ".join(r)+"\n" for r in rs))
    env=dict(os.environ,SCRATCH_IN=W+"/in3.txt",SCRATCH_OUT=W+"/out3.txt",FBL_BGN=str(k),**envs)
    subprocess.run([PROBE],env=env,check=True); return open(W+"/out3.txt").read().split()
base=run(rows,0); delta=[None]*len(rows)
for k in range(1,K+1):
    for sgn in (1,-1):
        o=run(rows,sgn*k)
        for j in range(len(rows)):
            if delta[j] is None and o[j]!=base[j]: delta[j]=sgn*k
out=[]
for r,d,b,e in zip(rows,delta,base,ex):
    if d is None: 
        if b!=e: print("far miss",r,b,e)
        continue
    eb=int(e,16); bb=int(b,16)
    lab=0 if eb==bb else (1 if (eb-bb)*(1 if d>0 else -1)==1 else 2)
    out.append(r+[d,b,e,lab])
json.dump(out,open(f"{W}/res_{newtag}.json","w"))
print(newtag,"rows",len(out),"match",sum(1 for o in out if o[6]==0),"flipped",sum(1 for o in out if o[6]==1),"other",sum(1 for o in out if o[6]==2))
