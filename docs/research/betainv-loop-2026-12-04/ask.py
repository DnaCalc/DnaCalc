"""ask.py <tag> <FUNC> <rowsfile>: engine (probe binary) against Excel via Touchstone; hex/T/F args per line.
Freezes predictions first, saves reply and misses, appends differing rows to bank-rows as WitnessSet JSON."""
import subprocess, sys, json, os, hashlib, datetime
REPO="/home/ubuntu/projects/DnaCalc/DnaCalc-docs"
sys.path.insert(0, REPO+"/tools/excel-service")
from client import Client, number, boolean
W="/home/ubuntu/codex-runs/fbl2/w"
tag,func,rowsfile=sys.argv[1:4]
rows=[l.split() for l in open(rowsfile) if l.strip()]
def engine(extra=None):
    open(W+"/in.txt","w").write("".join(func+" "+" ".join(r)+"\n" for r in rows))
    env=dict(os.environ,SCRATCH_IN=W+"/in.txt",SCRATCH_OUT=W+"/out.txt")
    if extra: env.update(extra)
    subprocess.run([os.environ.get("PROBE",REPO+"/target/debug/examples/fbl1_probe")],env=env,check=True)
    return open(W+"/out.txt").read().split()
def norm(s):
    if s.startswith("E:"):
        for c in ("Num","Div0","Value","NA","Ref","Name","Null"):
            if c.lower() in s.lower(): return "E:"+c
    return s
p1=[norm(x) for x in engine()]
raw=json.dumps({"rows":rows,"func":func,"pred":p1},sort_keys=True).encode(); open(f"{W}/frozen_{tag}.json","wb").write(raw)
print("frozen sha256",hashlib.sha256(raw).hexdigest()[:16],"rows",len(rows))
if os.environ.get("NOASK"): sys.exit()
def tv(a): return boolean(a=="T") if a in ("T","F") else number(a)
rep=Client().ask_many([(func,[[tv(a) for a in r] for r in rows])])[0]
json.dump(rep,open(f"{W}/reply_{tag}.json","w"))
def ex1(r):
    if r.get("bits"): return r["bits"]
    c=str(r.get("code") or r.get("value") or r.get("type"))
    m={"#NUM!":"Num","#DIV/0!":"Div0","#VALUE!":"Value","#N/A":"NA"}
    return "E:"+m.get(c,c)
ex=[ex1(r) for r in rep["rows"]]
print("engine",sum(a==b for a,b in zip(p1,ex)),"/",len(rows),"build",rep.get("excel_build"))
miss=[(r,a,e) for r,a,e in zip(rows,p1,ex) if a!=e]
json.dump(miss,open(f"{W}/miss_{tag}.json","w"))
json.dump([(r,a,e) for r,a,e in zip(rows,p1,ex)],open(f"{W}/all_{tag}.json","w"))
for r,a,e in miss[:int(os.environ.get("SHOW","12"))]:
    try: d=int(a,16)-int(e,16)
    except Exception: d=None
    print("  miss"," ".join(r),"engine",a,"excel",e,"ulp",d)
if miss and not os.environ.get("NOBANK"):
    now=datetime.datetime.now(datetime.timezone.utc).isoformat()
    ws={"format":"dnacalc-witness-set/1","function":func,"lane":"fbl2","timestamp":now,
        "readings":[{"id":"fbl2","lane":"fbl2","source":f"Touchstone fbl2 {tag}","excel_build":str(rep.get("excel_build")),
                     "cpu":"AMD Ryzen 7 4800H with Radeon Graphics","platform":"Windows","timestamp":now}],
        "witnesses":[]}
    for i,(r,a,e) in enumerate(miss):
        w={"id":f"fbl2-{tag}-{i:04d}","args":[(True if x=="T" else False) if x in("T","F") else "0x"+x for x in r],"reading":"fbl2"}
        if e.startswith("E:"): w["expected_bits"]="error:"+e[2:]
        else: w["expected_bits"]="0x"+e
        ws["witnesses"].append(w)
    json.dump(ws,open(f"/home/ubuntu/codex-runs/fbl2/bank-rows/{func}-{tag}.json","w"),indent=1)
