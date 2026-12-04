"""End to end: engine BINOM.DIST(0,16,p,FALSE) answers against every Excel reply collected, per form."""
import json,subprocess,os,sys
W="/home/ubuntu/codex-runs/fbl1/w"
sets={}
fz=json.load(open(W+'/frozen_t2.json'))['rows']; rep=json.load(open(W+'/reply_t2.json'))['rows']
sets['t2']=[(r[0],rep[i]['bits']) for i,r in enumerate(fz)]
fz=json.load(open(W+'/frozen_s1.json'))['rows']; rep=json.load(open(W+'/reply_s1.json'))['rows']
sets['s1']=[(r.split()[0],rep[i]['bits']) for i,r in enumerate(fz)]
fz=json.load(open(W+'/frozen_v1.json'))['rows']; rep=json.load(open(W+'/reply_v1.json'))['rows']
sets['v1']=[(r[0],rep[i]['bits']) for i,r in enumerate(fz)]
def engine(us,form):
    open(W+"/in.txt","w").write("".join(f"BINOM.DIST 0000000000000000 4030000000000000 {format(int(u,16)^(1<<63),'016x')} F\n" for u in us))
    env=dict(os.environ,SCRATCH_IN=W+"/in.txt",SCRATCH_OUT=W+"/out.txt",FBL_FORM=str(form))
    subprocess.run(["/home/ubuntu/projects/DnaCalc/DnaCalc-docs/target/debug/examples/fbl1_probe"],env=env,check=True)
    return open(W+"/out.txt").read().split()
miss=[]
for k,v in sets.items():
    us=[a for a,b in v]
    for form in (0,1):
        out=engine(us,form); ok=sum(o==b for o,(a,b) in zip(out,v))
        print(k,"form",form,ok,"/",len(v))
        if form==1: miss+=[(k,a,o,b) for o,(a,b) in zip(out,v) if o!=b]
for m in miss: print("miss",m)
json.dump(miss,open(W+"/e2e_miss.json","w"))
