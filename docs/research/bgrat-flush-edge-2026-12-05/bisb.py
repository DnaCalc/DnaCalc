"""bisb.py <tag>: bisect in b the smallest b with nonzero BETA.DIST(x,a,b,TRUE); pts = [[xhex,ahex,blo,bhi]] (zero at blo, nonzero at bhi)"""
import sys, json, struct
sys.path.insert(0, "/home/ubuntu/projects/DnaCalc/DnaCalc-docs/tools/excel-service")
from client import Client, number, boolean
def bits(v): return struct.unpack('>Q',struct.pack('>d',v))[0]
def hx(i): return "%016x"%i
tag=sys.argv[1]; pts=json.load(open(f"pts_{tag}.json"))
lo=[bits(p[2]) for p in pts]; hi=[bits(p[3]) for p in pts]
C=Client(); log=[]
def ask(bl):
    rep=C.ask_many([("BETA.DIST",[[number(p[0]),number(p[1]),number(hx(b)),boolean(True)] for p,b in zip(pts,bl)])])[0]
    return [r.get("bits") or "ERR" for r in rep["rows"]]
rl=ask(lo); rh=ask(hi); Z="0000000000000000"
ok=[a==Z and b not in (Z,"ERR") for a,b in zip(rl,rh)]
print("bracketed",sum(ok),len(pts)); val=list(rh)
while any(h-l>1 for l,h,o in zip(lo,hi,ok) if o):
    mid=[(l+h)//2 for l,h in zip(lo,hi)]; rm=ask(mid)
    for i,(m,r) in enumerate(zip(mid,rm)):
        if not ok[i] or hi[i]-lo[i]<=1: continue
        log.append((pts[i][0],pts[i][1],hx(m),r))
        if r==Z: lo[i]=m
        else: hi[i]=m; val[i]=r
json.dump({"edges":[{"x":p[0],"a":p[1],"b_lo":hx(l),"b_hi":hx(h),"ok":o,"val_hi":v} for p,l,h,o,v in zip(pts,lo,hi,ok,val)],"log":log},open(f"bedges_{tag}.json","w"))
