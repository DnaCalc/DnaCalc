import json,sys,collections
res=json.load(open(f"/home/ubuntu/codex-runs/fbl1/w/res_{sys.argv[1]}.json"))
b=collections.defaultdict(lambda:[0,0,0,0])
for x in res:
    if len(x["excel"])!=1: continue
    e=x["excel"][0]; o=x["ours"]
    key=round(x["delta"]*2)/2
    b[key][0]+=1; b[key][1]+= (e>=1); b[key][2]+=(o>=1); b[key][3]+=(e!=o)
print("delta  n  excel_hi ours_hi differ")
for k in sorted(b): print(f"{k:5.1f} {b[k][0]:4d} {b[k][1]:4d} {b[k][2]:4d} {b[k][3]:4d}")
d=collections.Counter()
for x in res:
    if len(x["excel"])!=1: continue
    d[(x["excel"][0]-x["ours"])]+=1
print(d)
