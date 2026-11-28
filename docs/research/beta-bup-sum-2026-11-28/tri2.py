import json
from collections import Counter, defaultdict
from lbt import *
import e13
d=json.load(open(W+"e18-engine.json")); ex=json.load(open(W+"e18-excel.json"))["ans"]
by=defaultdict(list)
for (g,fn,args,_),e,x in zip(d["rows"],ex,d["cur"]):
    if x!=e and not e.startswith("E:") and not x.startswith("E:"): by[g].append((fn,[a if a=="T" else f(a) for a in args],int(x,16)-int(e,16)))
for g,v in by.items():
    print("==",g,len(v),"ulp offsets:",sorted(Counter(min(max(o,-9),9) for _,_,o in v).items()))
    for fn,args,o in v[:6]: print("    %s(%s) ours-excel %+d"%(fn,", ".join(a if a=="T" else "%.6g"%a for a in args),o))
ex13=json.load(open(W+"e13-excel.json"))["ans"]; fin=json.load(open(W+"e13-fin.json"))
t=[(f(a[0]),f(a[1]),int(x,16)-int(e,16)) for (g,fn,a),e,x in zip(e13.rows,ex13,fin) if g=="C T.DIST.2T" and x!=e]
print("== E13 T.DIST.2T misses",len(t),"by df:",sorted(Counter(int(df) for _,df,_ in t).items()))
print("   z=df/(df+x^2) range:",min(df/(df+x*x) for x,df,_ in t),max(df/(df+x*x) for x,df,_ in t),"offsets",sorted(Counter(o for _,_,o in t).items()))
