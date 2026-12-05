from decimal import Decimal as D, getcontext
import json, struct, glob
getcontext().prec=60
def f(h): return struct.unpack('>d',bytes.fromhex(h))[0]
G=D(2)**-43
n=ok=0; fr=[]
for fn in ("edges_t0.json","edges_t1.json","edges_t2.json","edges_t3.json"):
    for e in json.load(open(fn))["edges"]:
        if not e["ok"]: continue
        lo=D(f(e["b_lo"])).ln()/G; hi=D(f(e["b_hi"])).ln()/G
        # straddle a midpoint k+0.5 ?
        import math
        s = math.floor(lo-D("0.5"))!=math.floor(hi-D("0.5"))
        s2= math.floor(lo)!=math.floor(hi)
        n+=1; ok+=s; fr.append((float(hi%1),s,s2))
print("edges",n,"straddle RN boundary of ln b:",ok, " straddle truncation boundary:",sum(x[2] for x in fr))
print(sorted(set(round(x[0],3) for x in fr))[:12])
