"""Score engine variants (env settings) on the near-boundary bgrat rows with Excel answers.
bg_score.py <tag> single  -> each mask bit alone;  bg_score.py <tag> ENV=VAL ... -> one setting; 'greedy' -> greedy bit search."""
import sys, json, os, subprocess
W="/home/ubuntu/codex-runs/fbl1/w"; PROBE="/home/ubuntu/projects/DnaCalc/DnaCalc-docs/target/debug/examples/fbl1_probe"
tag=sys.argv[1]; res=json.load(open(f"{W}/res_{tag}.json"))
rows=[r[:3] for r in res]; ex=[r[5] for r in res]
open(W+"/in4.txt","w").write("".join("BETADIST "+" ".join(r)+"\n" for r in rows))
def score(envs):
    env=dict(os.environ,SCRATCH_IN=W+"/in4.txt",SCRATCH_OUT=W+f"/out4.txt",**{k:str(v) for k,v in envs.items()})
    subprocess.run([PROBE],env=env,check=True)
    out=open(W+"/out4.txt").read().split()
    return sum(a==b for a,b in zip(out,ex))
NB=31
if sys.argv[2]=="single":
    print("base",score({}),"/",len(rows))
    for b in range(NB): print("bit",b,score({"FBL_BGM":1<<b}))
elif sys.argv[2]=="greedy":
    mask=int(sys.argv[3]) if len(sys.argv)>3 else 0; best=score({"FBL_BGM":mask}); print("start",mask,best)
    improved=True
    while improved:
        improved=False; cand=[]
        for b in range(NB):
            sc=score({"FBL_BGM":mask^(1<<b)}); cand.append((sc,b))
        sc,b=max(cand)
        if sc>best: mask^=1<<b; best=sc; improved=True; print("flip bit",b,"->",best,"mask",mask,flush=True)
    print("final mask",mask,best,"/",len(rows))
else:
    envs=dict(kv.split("=",1) for kv in sys.argv[2:]); print(envs,score(envs),"/",len(rows))
