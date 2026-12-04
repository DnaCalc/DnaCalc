"""Find BETADIST rows in the direct bgrat arm whose 80-bit product u*summ is within K units of a binary64 rounding
boundary, with the signed distance: delta = smallest nudge k (in 2^-64 units of the significand) that flips the answer.
out: /tmp/fbl1_bgties.txt lines "x a b delta" (delta>0: +delta units flips up; <0: flips down)."""
import random,struct,subprocess,os,sys
W="/home/ubuntu/codex-runs/fbl1/w"; PROBE="/home/ubuntu/projects/DnaCalc/DnaCalc-docs/target/debug/examples/fbl1_probe"
seed=int(sys.argv[1]); n=int(sys.argv[2]); K=int(sys.argv[3]); bmode=sys.argv[4] if len(sys.argv)>4 else "mix"
random.seed(seed)
h=lambda x: struct.pack('>d',x).hex()
rows=[]
if bmode=="shapes":
    nshape=int(sys.argv[5]); per=n//nshape
    for sidx in range(nshape):
        a=random.choice([float(random.randint(15,60)), random.randint(30,120)/2, random.uniform(15,60)])
        b=random.choice([0.5,0.24,0.2,0.3,0.75,random.uniform(0.05,0.999)])
        for i in range(per): rows.append((h(random.uniform(0.7,0.98)),h(a),h(b)))
    n=len(rows)
else:
  for i in range(n):
    a=random.choice([float(random.randint(15,60)), random.randint(30,120)/2, random.uniform(15,60)])
    b=0.5 if bmode=="half" else random.choice([0.5,0.24,0.2,0.3,0.75,random.uniform(0.05,0.999)])
    x=random.uniform(0.7,0.98)
    rows.append((h(x),h(a),h(b)))
def run(rs,k):
    open(W+"/in3.txt","w").write("".join("BETADIST "+" ".join(r)+"\n" for r in rs))
    env=dict(os.environ,SCRATCH_IN=W+"/in3.txt",SCRATCH_OUT=W+"/out3.txt",FBL_BGN=str(k))
    subprocess.run([PROBE],env=env,check=True)
    return open(W+"/out3.txt").read().split()
base=run(rows,0); up=run(rows,K); dn=run(rows,-K)
near=[i for i in range(n) if up[i]!=base[i] or dn[i]!=base[i]]
sub=[rows[i] for i in near]; b0=[base[i] for i in near]
delta=[None]*len(sub)
for k in range(1,K+1):
    for sgn in (1,-1):
        o=run(sub,sgn*k)
        for j in range(len(sub)):
            if delta[j] is None and o[j]!=b0[j]: delta[j]=sgn*k
with open(f"/tmp/fbl1_bgties_{seed}.txt","w") as f:
    for r,d,b in zip(sub,delta,b0):
        if d is not None: f.write(" ".join(r)+f" {d} {b}\n")
print(n,"rows",len(sub),"near ties")
