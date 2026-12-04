import json,os,subprocess,sys,itertools
from fractions import Fraction as Fr
W="/home/ubuntu/codex-runs/fbl1/w"; PROBE="/home/ubuntu/projects/DnaCalc/DnaCalc-docs/target/debug/examples/fbl1_probe"
sh=json.load(open(f"{W}/shape_eps_{sys.argv[1]}.json"))
open(W+"/in5.txt","w").write("".join(f"BETADIST 3fe8000000000000 {s[6]} {s[7]}\n" for s in sh))
def ext(hx):
    v=int(hx.replace("Ext80(0x","").rstrip(")"),16); m=v&((1<<64)-1); se=v>>64; sign=-1 if se>>15 else 1; e=(se&0x7fff)-16383-63
    return sign*Fr(m)*Fr(2)**e
env=dict(os.environ,SCRATCH_IN=W+"/in5.txt",SCRATCH_OUT=W+"/out5.txt",FBL_DUMP="1",**dict(kv.split("=") for kv in sys.argv[2:]))
p=subprocess.run([PROBE],env=env,check=True,capture_output=True,text=True)
base=[[ext(t) for t in l.split()[1:]] for l in p.stderr.split("\n") if l.startswith("FBLG")]
gt=subprocess.run([W+"/gtrue"],input="".join(f"{s[6]} {s[7]}\n" for s in sh),capture_output=True,text=True).stdout.split("\n")
E_=[]
for s,bv,l in zip(sh,base,gt):
    v=[Fr(float.fromhex(t)) for t in l.split()]; tr=[v[2*i]+v[2*i+1] for i in range(6)]   # g t1 t2 t3 t4 t4n
    U=2**63
    e=[float((bv[1]-tr[1])*U), float((bv[2]-tr[2])*U), float(-(bv[3]-tr[3])*U), float((bv[4]-tr[4])*U), float((bv[4]-tr[5])*U)]  # our error contributions to g: t1,t2,-t3,t4(exact n),t4(stored n)
    etot=float((bv[0]-tr[0])*U)
    E_.append((s,e,etot))
    if os.environ.get("V"): print("a %8.4f b %.4f eps [%7.2f,%7.2f]  our errors: t1 %7.2f t2 %7.2f t3 %7.2f t4 %7.2f (t4 stored-n %7.2f) total %7.2f"%(s[0],s[1],s[2],s[3],*e,etot))
# which subset of our errors does Excel NOT share?  eps = -(sum over subset of our errors)
names=["t1","t2","t3","t4x","t4n"]
for r in range(0,5):
    for sub in itertools.combinations(range(5),r):
        if 3 in sub and 4 in sub: continue
        ok=near=0
        for s,e,etot in E_:
            d=-sum(e[i] for i in sub)
            ok+= s[2]-1e-6<=d<=s[3]+1e-6; near+= s[2]-1.5<=d<=s[3]+1.5
        print("Excel exact in",[names[i] for i in sub],": inside",ok,"within1.5",near,"/",len(E_))
