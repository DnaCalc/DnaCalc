import json, os, sys
from collections import Counter, defaultdict
from lbt import *
import e13
rows=e13.rows
ex=json.load(open(W+"e13-excel.json"))["ans"]; bef=json.load(open(W+"e13-before.json")); aft=json.load(open(W+"e13-after.json"))
if sys.argv[1]=="alt":
    os.environ["LB1_BGT1"]="1"
    alt=e13.engine("e13alt"); json.dump(alt,open(W+"e13-alt.json","w"))
    tab=defaultdict(Counter)
    for (g,_,_),e,y,z in zip(rows,ex,aft,alt):
        tab[g]["n"]+=1; tab[g]["after ok"]+=(y==e); tab[g]["alt ok"]+=(z==e); tab[g]["gained"]+=(y!=e and z==e); tab[g]["lost"]+=(y==e and z!=e)
    for g in sorted(tab): print("%-24s"%g,dict(tab[g]))
elif sys.argv[1]=="miss":
    for (g,fn,args),e,x,y in zip(rows,ex,bef,aft):
        if y!=e and (len(sys.argv)<3 or sys.argv[2] in g):
            vals=[a if a in ("T","F") else "%.6g"%f(a) for a in args]
            print("%-22s %s(%s) excel-after %+d  before %+d"%(g,fn,", ".join(vals),int(e,16)-int(y,16),int(e,16)-int(x,16)))
