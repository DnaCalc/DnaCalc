"""E16: fresh rows for the b > 1 recurrence loop. Engine now (b<=1 fixed) vs unified (LB1_BGT1), frozen, then Excel."""
import json, random, sys, os
from collections import Counter, defaultdict
from lbt import *
random.seed(20261128_16)
T="T"; Fl="F"
rows=[]
for _ in range(1500):
    n=random.randint(2,200); k=random.randint(0,n); p=random.uniform(0.02,0.98)
    rows.append(("BINOM.DIST","BINOM.DIST",[b(float(k)),b(float(n)),b(p),T]))
for _ in range(500):
    n=random.randint(2,120); k=random.randint(0,n); p=random.uniform(0.02,0.98)
    rows.append(("BINOMDIST","BINOMDIST",[b(float(k)),b(float(n)),b(p),T]))
for _ in range(1000):
    f_=random.randint(0,80); s=random.randint(1,40); p=random.uniform(0.02,0.98)
    rows.append(("NEGBINOM.DIST","NEGBINOM.DIST",[b(float(f_)),b(float(s)),b(p),T]))
for _ in range(300):
    n=random.randint(4,120); s1=random.randint(0,n); s2=random.randint(s1,n); p=random.uniform(0.02,0.98)
    rows.append(("BINOM.DIST.RANGE","BINOM.DIST.RANGE",[b(float(n)),b(p),b(float(s1)),b(float(s2))]))
for _ in range(1500):
    f_=b(random.uniform(0.05,6.0)); d1=b(float(random.randint(3,60))); d2=b(float(random.randint(3,60)))
    rows.append(("F.DIST","F.DIST",[f_,d1,d2,T])); rows.append(("F.DIST.RT","F.DIST.RT",[f_,d1,d2]))
for _ in range(500):
    f_=b(random.uniform(0.05,6.0)); d1=b(float(random.randint(3,60))); d2=b(float(random.randint(3,60)))
    rows.append(("FDIST","FDIST",[f_,d1,d2]))
for _ in range(2000):
    a=random.randint(3,80)/2; bb=random.randint(3,80)/2
    rows.append(("BETA.DIST half-integer","BETA.DIST",[b(random.uniform(0.02,0.98)),b(a),b(bb),T]))
for _ in range(1000):
    rows.append(("BETA.DIST random a,b>1","BETA.DIST",[b(random.uniform(0.02,0.98)),b(random.uniform(1.05,40)),b(random.uniform(1.05,40)),T]))
for _ in range(500):
    a=random.randint(3,80)/2; bb=random.randint(3,80)/2
    rows.append(("BETADIST half-integer","BETADIST",[b(random.uniform(0.02,0.98)),b(a),b(bb)]))
def engine(tag):
    out=rust(["call %s %s"%(fn," ".join(args)) for _,fn,args in rows],tag)
    return [o[0] for o in out]
def excel():
    byfn=defaultdict(list)
    for i,(_,fn,args) in enumerate(rows): byfn[fn].append(i)
    ans=[None]*len(rows)
    from client import Client, number, boolean
    ex=Client()
    for fn,idx in byfn.items():
        rep=ex.ask(fn,[[boolean(a==T) if a in (T,Fl) else number(a) for a in rows[i][2]] for i in idx],echo_inputs=False)
        for i,a in zip(idx,rep["rows"]):
            ans[i]=a["bits"] if a.get("type")=="number" else "E:"+json.dumps(a,sort_keys=True)
        meta={"build":rep.get("excel_build"),"env":rep.get("env_id")}
    return ans,meta
if __name__=="__main__":
    step=sys.argv[1]
    if step=="engine":
        os.environ.pop("LB1_BGT1",None)
        v=engine("e16now"); json.dump(v,open(W+"e16-now.json","w"))
        os.environ["LB1_BGT1"]="1"
        v2=engine("e16uni"); json.dump(v2,open(W+"e16-uni.json","w"))
        txt=("E16 frozen 2026-11-28 (lb1 run 2): the b > 1 recurrence loop is the same routine as the twenty-term sum "
             "(Horner over c0..c(n-2) in binary64 plus the stored last term c(n-1)*exp((n-1) ln x), operands (apb+i)-1). "
             "Prediction: on the rows the change touches, unified wins at least 9 of 10 against the current forward sum; "
             "rows exact now and wrong after: at most 1% of touched rows. Measured on E13 after the answers were known: "
             "BINOM.DIST 835 -> 990 of 1,000 (2 lost), NEGBINOM.DIST 450 -> 597 of 600.")
        print("frozen sha256",freeze("e16",{"text":txt,"rows":rows,"now":v,"unified":v2}))
        print("touched:",Counter(g for (g,_,_),x,y in zip(rows,v,v2) if x!=y))
    elif step=="ask":
        ans,meta=excel(); json.dump({"ans":ans,"meta":meta},open(W+"e16-excel.json","w"))
        now=json.load(open(W+"e16-now.json")); uni=json.load(open(W+"e16-uni.json"))
        tab=defaultdict(Counter)
        for (g,_,_),e,x,y in zip(rows,ans,now,uni):
            tab[g]["n"]+=1; tab[g]["now ok"]+=(x==e); tab[g]["unified ok"]+=(y==e)
            tab[g]["gained"]+=(x!=e and y==e); tab[g]["lost"]+=(x==e and y!=e); tab[g]["touched"]+=(x!=y)
        for g in sorted(tab): print("%-26s"%g,dict(tab[g]))
        print(meta)
