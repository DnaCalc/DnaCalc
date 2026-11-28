"""Witness-reference rows of the b > 1 callers: engine now vs unified loop vs recorded Excel."""
import json, csv, os, sys
from collections import Counter, defaultdict
from lbt import *
REF=REPO+"/crates/calc-func/witness-reference/"
FNS=["BINOM.DIST","BINOMDIST","NEGBINOM.DIST","F.DIST","FDIST","F.DIST.RT","BETA.DIST","BETADIST","BINOM.DIST.RANGE","NEGBINOMDIST"]
rows=[]
for fn in FNS:
    p=REF+fn+".tsv"
    if not os.path.exists(p): continue
    for r in csv.DictReader(open(p),delimiter="\t"):
        args=json.loads(r["args"])
        if not all(isinstance(a,bool) or (isinstance(a,str) and a.startswith("0x")) for a in args): continue
        if not r["excel"].startswith("0x"): continue
        rows.append((fn,r["id"],[("T" if a else "F") if isinstance(a,bool) else a[2:] for a in args],r["excel"][2:],r["class"],json.loads(r["reading"]).get("excel_build")))
def engine(tag):
    lines=[]
    for fn,_,args,_,_,_ in rows:
        a=list(args)
        lines.append("call %s %s"%(fn," ".join(a)))
    return [o[0] for o in rust(lines,tag)]
if __name__=="__main__":
    os.environ.pop("LB1_BGT1",None); now=engine("wrnow")
    os.environ["LB1_BGT1"]="1"; uni=engine("wruni")
    json.dump({"rows":rows,"now":now,"uni":uni},open(W+"wr.json","w"))
    tab=defaultdict(Counter)
    for (fn,_,_,e,cls,_),x,y in zip(rows,now,uni):
        k=(fn,cls)
        tab[k]["n"]+=1; tab[k]["now ok"]+=(x==e); tab[k]["uni ok"]+=(y==e); tab[k]["gained"]+=(x!=e and y==e); tab[k]["lost"]+=(x==e and y!=e)
    for k in sorted(tab): print("%-18s %-14s"%k,dict(tab[k]))
