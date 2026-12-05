"""dbgb.py <tag> ENV..: engine's stored u*s_no at each b-edge (units of 2^-1074 from DBL_MIN) at b_lo and b_hi."""
import sys, json, os, subprocess, struct
envs=dict(kv.split("=",1) for kv in sys.argv[2:] if "=" in kv)
d=json.load(open(f"bedges_{sys.argv[1]}.json")); E=[e for e in d["edges"] if e["ok"]]
rows=[]
for e in E: rows+= [[e["x"],e["a"],e["b_lo"],"T"],[e["x"],e["a"],e["b_hi"],"T"]]
open("in9.txt","w").write("".join("BETA.DIST "+" ".join(r)+"\n" for r in rows))
env=dict(os.environ,SCRATCH_IN="in9.txt",SCRATCH_OUT="out9.txt",FBL4_DBG="1",**envs)
p=subprocess.run(["/home/ubuntu/projects/DnaCalc/DnaCalc-docs/target/debug/examples/fbl1_probe"],env=env,capture_output=True,text=True)
vals=[]
for line in p.stderr.splitlines():
    if line.startswith("DBG"):
        kv=dict(x.split("=") for x in line.split()[1:]); vals.append((int(kv["usno"],16)&0x7fffffffffffffff)-0x0010000000000000)
assert len(vals)==len(rows),(len(vals),len(rows))
import collections
res=[(vals[2*i],vals[2*i+1]) for i in range(len(E))]
ok=sum(lo<0<=hi for lo,hi in res)
mid=sorted((lo+hi)/2 for lo,hi in res)
print(envs,"edges consistent",ok,"/",len(E),"engine offset (units) min %.0f q25 %.0f med %.0f q75 %.0f max %.0f"%(mid[0],mid[len(mid)//4],mid[len(mid)//2],mid[3*len(mid)//4],mid[-1]))
json.dump([(e["x"],e["a"],e["b_hi"],lo,hi) for e,(lo,hi) in zip(E,res)],open("dbgb_out.json","w"))
