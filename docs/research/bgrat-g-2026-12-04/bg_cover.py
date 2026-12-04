import json,os,subprocess,sys
W="/home/ubuntu/codex-runs/fbl1/w"; PROBE="/home/ubuntu/projects/DnaCalc/DnaCalc-docs/target/debug/examples/fbl1_probe"
tag=sys.argv[1]
res=json.load(open(f"{W}/res_{tag}.json")); rows=[r[:3] for r in res]; ex=[r[5] for r in res]
open(W+"/in4.txt","w").write("".join("BETADIST "+" ".join(r)+"\n" for r in rows))
def run(envs):
    env=dict(os.environ,SCRATCH_IN=W+"/in4.txt",SCRATCH_OUT=W+"/out4.txt",**envs)
    subprocess.run([PROBE],env=env,check=True); return open(W+"/out4.txt").read().split()
names={1:"nu",2:"lnx",3:"z",4:"r",5:"q",6:"s_n",7:"s_a",8:"rl",9:"lp1",10:"lp2",11:"h2",12:"h"}
base=run({}); print("base",sum(a==b for a,b in zip(base,ex)),"/",len(rows))
for i in (sys.argv[2].split(",") if len(sys.argv)>2 else names):
    i=int(i); outs={0:base}
    for k in (-2,-1,1,2): outs[k]=run({"FBL_NX":str(i),"FBL_NK":str(k)})
    c1=sum(any(outs[k][j]==ex[j] for k in (-1,0,1)) for j in range(len(rows)))
    c2=sum(any(outs[k][j]==ex[j] for k in (-2,-1,0,1,2)) for j in range(len(rows)))
    ch=sum(outs[1][j]!=base[j] for j in range(len(rows)))
    print(f"{names[i]:4s} +1 changes {ch:5d} rows; Excel reachable within 1 ulp: {c1}, within 2: {c2}",flush=True)
