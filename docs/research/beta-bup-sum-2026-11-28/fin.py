"""Final rule in the engine: E13, E16 and witness-reference rows against the recorded Excel answers."""
import json, os, sys
from collections import Counter, defaultdict
from lbt import *
import e13, e16
os.environ.pop("LB1_BGT1",None); os.environ.pop("LB1_S_OFFSET",None); os.environ.pop("LB1_OLD_BGT1",None)
tag=sys.argv[1] if len(sys.argv)>1 else "fin"
for name,mod,exf,prevf,prevname in (("E13",e13,"e13-excel.json","e13-after.json","after fix 1"),("E16",e16,"e16-excel.json","e16-now.json","after fix 1")):
    rows=mod.rows
    ex=json.load(open(W+exf))["ans"]; prev=json.load(open(W+prevf))
    cur=[o[0] for o in rust(["call %s %s"%(fn," ".join(args)) for _,fn,args in rows],tag)]
    json.dump(cur,open(W+"%s-%s.json"%(name.lower(),tag),"w"))
    tab=defaultdict(Counter)
    for (g,_,_),e,x,y in zip(rows,ex,prev,cur):
        tab[g]["n"]+=1; tab[g][prevname]+=(x==e); tab[g]["final"]+=(y==e); tab[g]["gained"]+=(x!=e and y==e); tab[g]["lost"]+=(x==e and y!=e)
    print("==",name)
    for g in sorted(tab): print("  %-26s"%g,dict(tab[g]))
d=json.load(open(W+"wr.json"))
lines=["call %s %s"%(fn," ".join(args)) for fn,_,args,_,_,_ in d["rows"]]
cur=[o[0] for o in rust(lines,tag)]
c=Counter()
for (fn,id_,args,e,cls,build),x,y in zip(d["rows"],d["now"],cur): c[(x==e,y==e)]+=1
print("== witness-reference rows:",len(d["rows"]),"after fix 1 ok",sum(v for k,v in c.items() if k[0]),"final ok",sum(v for k,v in c.items() if k[1]),"gained",c[(False,True)],"lost",c[(True,False)])
