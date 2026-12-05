"""helpers: ask(func, rows[, envs]) -> (engine list, excel list); rows hex/T/F; appends differing rows to bank."""
import sys, json, os, struct, datetime, hashlib
sys.path.insert(0, "/home/ubuntu/projects/DnaCalc/DnaCalc-docs/tools/excel-service")
from client import Client, number, boolean
from eng import engine
W="/home/ubuntu/codex-runs/fbl4/w"; BANK="/home/ubuntu/codex-runs/fbl4/bank-rows"
def hx(v): return struct.pack('>d',v).hex()
def fb(h): return struct.unpack('>d',bytes.fromhex(h))[0]
def tv(a): return boolean(a=="T") if a in ("T","F") else number(a)
def excel(func, rows):
    rep=Client().ask_many([(func,[[tv(a) for a in r] for r in rows])])[0]
    out=[]
    for r in rep["rows"]:
        if r.get("bits"): out.append(r["bits"])
        else:
            c=str(r.get("code") or r.get("value") or r.get("type")); m={"#NUM!":"Num","#DIV/0!":"Div0","#VALUE!":"Value","#N/A":"NA"}
            out.append("E:"+m.get(c,c))
    return out, str(rep.get("excel_build"))
def norm(s):
    if s.startswith("E:"):
        for c in ("Num","Div0","Value","NA","Ref","Name","Null"):
            if c.lower() in s.lower(): return "E:"+c
    return s
def bank(tag, func, miss, build):
    if not miss: return
    now=datetime.datetime.now(datetime.timezone.utc).isoformat()
    ws={"format":"dnacalc-witness-set/1","function":func,"lane":"fbl4","timestamp":now,
        "readings":[{"id":"fbl4","lane":"fbl4","source":f"Touchstone fbl4 {tag}","excel_build":build,
                     "cpu":"AMD Ryzen 7 4800H with Radeon Graphics","platform":"Windows","timestamp":now}],"witnesses":[]}
    for i,(r,a,e) in enumerate(miss):
        w={"id":f"fbl4-{tag}-{i:04d}","args":[(x=="T") if x in("T","F") else "0x"+x for x in r],"reading":"fbl4"}
        if e.startswith("E:"): w["expected_bits"]="error:"+e[2:]
        else: w["expected_bits"]="0x"+e
        ws["witnesses"].append(w)
    json.dump(ws,open(f"{BANK}/{func}-{tag}.json","w"),indent=1)
def ask(tag, func, rows, envs=None, nobank=False):
    eng=[norm(x) for x in engine(func,rows,envs)]
    raw=json.dumps({"rows":rows,"func":func,"pred":eng},sort_keys=True).encode(); open(f"{W}/frozen_{tag}.json","wb").write(raw)
    sha=hashlib.sha256(raw).hexdigest()[:16]
    ex,build=excel(func,rows)
    json.dump([rows,eng,ex],open(f"{W}/all_{tag}.json","w"))
    miss=[(r,a,e) for r,a,e in zip(rows,eng,ex) if a!=e]
    if not nobank and not envs: bank(tag,func,miss,build)
    print(f"{tag}: engine {len(rows)-len(miss)} / {len(rows)}  frozen {sha} build {build}")
    return eng,ex
