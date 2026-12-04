"""Per-shape g under engine variants vs the measured offset interval. bg_g.py <tag> ENVSPEC ... (ENVSPEC = K=V,K=V)"""
import json,os,subprocess,sys
from fractions import Fraction as Fr
W="/home/ubuntu/codex-runs/fbl1/w"; PROBE="/home/ubuntu/projects/DnaCalc/DnaCalc-docs/target/debug/examples/fbl1_probe"
sh=json.load(open(f"{W}/shape_eps_{sys.argv[1]}.json"))
xs="3fe8000000000000"
open(W+"/in5.txt","w").write("".join(f"BETADIST {xs} {s[6]} {s[7]}\n" for s in sh))
def ext(hx):
    v=int(hx.replace("Ext80(0x","").rstrip(")"),16); m=v&((1<<64)-1); se=v>>64; sign=-1 if se>>15 else 1; e=(se&0x7fff)-16383-63
    return sign*Fr(m)*Fr(2)**e
def run(envs):
    env=dict(os.environ,SCRATCH_IN=W+"/in5.txt",SCRATCH_OUT=W+"/out5.txt",FBL_DUMP="1",**envs)
    p=subprocess.run([PROBE],env=env,check=True,capture_output=True,text=True)
    return [[ext(t) for t in l.split()[1:]] for l in p.stderr.split("\n") if l.startswith("FBLG")]
base=run({})
assert len(base)==len(sh),(len(base),len(sh))
def score(name,gs,verbose=False):
    ok=0; near=0
    for s,b,gv in zip(sh,base,gs):
        d=float((gv[0]-b[0])*2**63)
        inside= s[2]-1e-6<=d<=s[3]+1e-6
        ok+=inside; near+= (s[2]-1.5<=d<=s[3]+1.5)
        if verbose: print("  a %.4f b %.4f eps [%.2f,%.2f] variant %.2f %s"%(s[0],s[1],s[2],s[3],d,"ok" if inside else ""))
    print(f"{name}: inside interval {ok}/{len(sh)}  within 1.5 units {near}/{len(sh)}",flush=True)
score("base",base)
for spec in sys.argv[2:]:
    envs=dict(kv.split("=") for kv in spec.split(","))
    score(spec,run(envs),verbose=os.environ.get("V")=="1")
