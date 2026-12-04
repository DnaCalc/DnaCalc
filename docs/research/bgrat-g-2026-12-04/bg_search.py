"""Coordinate search over hook switches, scored on the per-shape offset intervals (shape_eps_<tag>.json)."""
import json,os,subprocess,sys,random
from fractions import Fraction as Fr
W="/home/ubuntu/codex-runs/fbl1/w"; PROBE="/home/ubuntu/projects/DnaCalc/DnaCalc-docs/target/debug/examples/fbl1_probe"
sh=json.load(open(f"{W}/shape_eps_{sys.argv[1]}.json"))
open(W+"/in5.txt","w").write("".join(f"BETADIST 3fe8000000000000 {s[6]} {s[7]}\n" for s in sh))
def ext(hx):
    v=int(hx.replace("Ext80(0x","").rstrip(")"),16); m=v&((1<<64)-1); se=v>>64; sign=-1 if se>>15 else 1; e=(se&0x7fff)-16383-63
    return sign*Fr(m)*Fr(2)**e
cache={}
def gs(cfg):
    key=tuple(sorted(cfg.items()))
    if key not in cache:
        env=dict(os.environ,SCRATCH_IN=W+"/in5.txt",SCRATCH_OUT=W+"/out5.txt",FBL_DUMP="1",**{k:str(v) for k,v in cfg.items()})
        p=subprocess.run([PROBE],env=env,check=True,capture_output=True,text=True)
        cache[key]=[ext(l.split()[1]) for l in p.stderr.split("\n") if l.startswith("FBLG")]
    return cache[key]
base=gs({})
def score(cfg):
    g=gs(cfg); ok=near=0
    for s,b,x in zip(sh,base,g):
        d=float((x-b)*2**63); ok+= s[2]-1e-6<=d<=s[3]+1e-6; near+= s[2]-1.0<=d<=s[3]+1.0
    return ok+near/100.0
bits={"FBL_XR":[1,2,4,8,64,128],"FBL_BGS":[1,2,4,8],"FBL_BGM":[1<<0,1<<1,1<<2,1<<3,1<<4,1<<20,1<<21],"FBL_BGU":[1]}
starts=[{"FBL_XR":71+128,"FBL_BGS":15,"FBL_BGM":0,"FBL_BGU":0},{"FBL_XR":0,"FBL_BGS":0,"FBL_BGM":0,"FBL_BGU":0}]
random.seed(1)
for i in range(3): starts.append({k:sum(b for b in v if random.random()<0.5) for k,v in bits.items()})
for cfg in starts:
    best=score(cfg); print("start",cfg,best,flush=True)
    improved=True
    while improved:
        improved=False; cand=[]
        for k,v in bits.items():
            for b in v:
                c=dict(cfg); c[k]^=b; cand.append((score(c),k,b))
        sc,k,b=max(cand)
        if sc>best: cfg[k]^=b; best=sc; improved=True
    print("  ->",cfg,best,flush=True)
