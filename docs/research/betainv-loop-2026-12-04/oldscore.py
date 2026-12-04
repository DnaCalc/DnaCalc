import json,struct,subprocess,os,glob,sys
def hx(f): return "%016x"%struct.unpack(">Q",struct.pack(">d",f))[0]
sets={}
DM=2.2250738585072014e-308
g2=json.load(open("/home/ubuntu/codex-runs/fzd4/probes/grid2.json"))
sets["fzd4-grid2"]=[("BETAINV %s %s %s"%(hx(10.0**-m[1]),hx(m[0]),hx(DM)), "E:Num" if v.startswith("#") else v) for m,v in g2]
g1=json.load(open("/home/ubuntu/codex-runs/fzd4/probes/grid1.json"))
sets["fzd4-grid1"]=[("BETAINV "+" ".join(m[:3]), "E:Num" if v.startswith("#") else v) for m,v in g1]
for f in sorted(glob.glob("/tmp/fzn3/?.txt.excel")):
    rows=[]
    for l in open(f):
        if " => " not in l: continue
        k,v=l.strip().split(" => "); k=k[6:]
        if v.startswith("{"):
            v="E:Num" if "#NUM!" in v else "E:other"
        rows.append((k,v))
    sets["fzn3-"+os.path.basename(f)[0]]=rows
for name,rows in sets.items():
    open("/tmp/fbl2/os_in.txt","w").write("\n".join(k for k,_ in rows)+"\n")
    e=dict(os.environ,SCRATCH_IN="/tmp/fbl2/os_in.txt",SCRATCH_OUT="/tmp/fbl2/os_out.txt")
    subprocess.run(["/home/ubuntu/projects/DnaCalc/DnaCalc-docs/target/debug/examples/fbl1_probe"],env=e,check=True)
    out=[("E:Num" if "Num" in o else o) for o in open("/tmp/fbl2/os_out.txt").read().split()]
    ok=sum(o==v for o,(k,v) in zip(out,rows))
    close=0
    for o,(k,v) in zip(out,rows):
        try:
            a=struct.unpack(">d",bytes.fromhex(o))[0]; b=struct.unpack(">d",bytes.fromhex(v))[0]
            if o!=v and abs(a-b)<=1e-9*abs(b): close+=1
        except Exception: pass
    print(name, ok,"/",len(rows),"(+%d within 1e-9)"%close)
    if "-v" in sys.argv:
        for o,(k,v) in zip(out,rows):
            if o!=v: print("   ",k,"ours",o,"excel",v)
