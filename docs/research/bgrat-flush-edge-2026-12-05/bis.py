"""bis.py <tag> : parallel bisection of the bgrat flush edge in b for a list of (x,a). Saves edges_<tag>.json"""
import sys, json, struct, os
sys.path.insert(0, "/home/ubuntu/projects/DnaCalc/DnaCalc-docs/tools/excel-service")
from client import Client, number, boolean
def bits(v): return struct.unpack('>Q',struct.pack('>d',v))[0]
def fb(i): return struct.unpack('>d',struct.pack('>Q',i))[0]
def hx(i): return "%016x"%i
tag=sys.argv[1]
pts=json.load(open(f"pts_{tag}.json"))   # list of [xhex, ahex]
DMIN=2.0**-1022
lo=[bits(3000*DMIN)]*len(pts); hi=[bits(40000*DMIN)]*len(pts)
C=Client()
def ask(bl):
    rep=C.ask_many([("BETA.DIST",[[number(p[0]),number(p[1]),number(hx(b)),boolean(True)] for p,b in zip(pts,bl)])])[0]
    return [int(r["bits"],16) if r.get("bits") else None for r in rep["rows"]], rep.get("excel_build")
rl,build=ask(lo); rh,_=ask(hi)
ratio_lo=[fb(r)/fb(b) for r,b in zip(rl,lo)]; ratio_hi=[fb(r)/fb(b) for r,b in zip(rh,hi)]
ok=[abs(a/b-1)>1e-3 for a,b in zip(ratio_lo,ratio_hi)]
print("build",build,"bracketed",sum(ok),"of",len(pts))
log=[]
while any(h-l>1 for l,h,o in zip(lo,hi,ok) if o):
    mid=[(l+h)//2 for l,h in zip(lo,hi)]
    rm,_=ask(mid)
    for i,(m,r) in enumerate(zip(mid,rm)):
        if not ok[i] or hi[i]-lo[i]<=1: continue
        q=fb(r)/fb(m)
        log.append((pts[i],hx(m),hx(r)))
        if abs(q-ratio_lo[i])<abs(q-ratio_hi[i]): lo[i]=m
        else: hi[i]=m
out=[{"x":p[0],"a":p[1],"b_lo":hx(l),"b_hi":hx(h),"ok":o,"rlo":a,"rhi":b} for p,l,h,o,a,b in zip(pts,lo,hi,ok,ratio_lo,ratio_hi)]
json.dump({"build":build,"edges":out,"log":log},open(f"edges_{tag}.json","w"))
print("done",len(out))
