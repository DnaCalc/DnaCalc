import json,sys,collections,struct
from fractions import Fraction as Fr
def f(h): return struct.unpack('>d',bytes.fromhex(h))[0]
def nxt(x): return struct.unpack('>d',struct.pack('>Q',struct.unpack('>Q',struct.pack('>d',x))[0]+1))[0]
res=[]
for t in sys.argv[1:]:
    rr=json.load(open(f"/home/ubuntu/codex-runs/fbl1/w/res_{t}.json"))
    fz=json.load(open(f"/home/ubuntu/codex-runs/fbl1/w/frozen_{t}.json"))["rows"]
    for a,b in zip(rr,fz): a["so"]=b[7]; a["tag"]=t
    res+=rr
tab=collections.defaultdict(collections.Counter)
rows=[]
for x in res:
    if len(x["excel"])!=1: continue
    v=abs(f(x["v"])); tail=f(x["tail"]); slo=None
    # reconstruct S_lo from ours offset: need S_lo bits; stored as ours - offset -> recompute
    sob=int(x["so"],16)
    slb=sob-x["ours"]
    sl=struct.unpack('>d',struct.pack('>Q',slb))[0]; sh=nxt(sl)
    mid=(Fr(sl)+Fr(sh))/2
    ulpT=Fr(nxt(tail))-Fr(tail)
    m=(Fr(tail)-(mid-Fr(v)))/ulpT
    even_hi = (slb&1)==1   # tie goes to even: hi if sl odd
    x["m"]=float(m); x["even_hi"]=even_hi; x["hi"]=x["excel"][0]>=1
    key=(float(m), even_hi if m==0 else None)
    tab[key][x["hi"]]+=1
    x["se"]=format(slb+x["excel"][0],'016x')
    rows.append(x)
print("m (ours tail - threshold, ulps) / tie->hi? : excel lo, excel hi")
for k in sorted(tab,key=lambda k:(k[0],str(k[1]))):
    if abs(k[0])<=4: print(k, tab[k][False], tab[k][True])
json.dump(rows,open("/home/ubuntu/codex-runs/fbl1/w/rows_m.json","w"))
open("/home/ubuntu/codex-runs/fbl1/w/rows_all.txt","w").write("".join(f"{x['u']} {x['se']}\n" for x in rows))
