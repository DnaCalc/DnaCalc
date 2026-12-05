"""bisa.py <tag>: bisect in a (bits) the largest a with nonzero BETA.DIST(x,a,b,TRUE); pts_<tag>.json = [[xhex,bhex,alo,ahi]]"""
import sys, json, struct
sys.path.insert(0, "/home/ubuntu/projects/DnaCalc/DnaCalc-docs/tools/excel-service")
from client import Client, number, boolean
def bits(v): return struct.unpack('>Q',struct.pack('>d',v))[0]
def hx(i): return "%016x"%i
tag=sys.argv[1]; pts=json.load(open(f"pts_{tag}.json"))
lo=[bits(p[2]) for p in pts]; hi=[bits(p[3]) for p in pts]
C=Client(); log=[]
def ask(al):
    rep=C.ask_many([("BETA.DIST",[[number(p[0]),number(hx(a)),number(p[1]),boolean(True)] for p,a in zip(pts,al)])])[0]
    return [r.get("bits") or "ERR" for r in rep["rows"]]
rl=ask(lo); rh=ask(hi)
ok=[a!="0000000000000000" and b=="0000000000000000" for a,b in zip(rl,rh)]
print("bracketed",sum(ok),len(pts)); val=list(rl)
while any(h-l>1 for l,h,o in zip(lo,hi,ok) if o):
    mid=[(l+h)//2 for l,h in zip(lo,hi)]; rm=ask(mid)
    for i,(m,r) in enumerate(zip(mid,rm)):
        if not ok[i] or hi[i]-lo[i]<=1: continue
        log.append((pts[i][0],hx(m),pts[i][1],r))
        if r!="0000000000000000": lo[i]=m; val[i]=r
        else: hi[i]=m
json.dump({"edges":[{"x":p[0],"b":p[1],"a_lo":hx(l),"a_hi":hx(h),"ok":o,"val_lo":v} for p,l,h,o,v in zip(pts,lo,hi,ok,val)],"log":log},open(f"aedges_{tag}.json","w"))
