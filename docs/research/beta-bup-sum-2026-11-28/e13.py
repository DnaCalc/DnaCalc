"""E13: fresh rows across the callers of the twenty-term sum. Engine before/after, frozen, then Excel."""
import json, random, sys
from collections import Counter, defaultdict
from lbt import *
random.seed(20261128_13)
T="T"; Fl="F"
rows=[]   # (group, fn, [args as hex or T/F])
half=[k/2 for k in range(3,31)]
for _ in range(2400):
    a=random.choice(half); bb=random.choice([0.5,0.25,0.75,0.125,0.875,0.0625,0.3125])
    rows.append(("A beta few-bit","BETA.DIST",[b(random.uniform(0.70,0.96)),b(a),b(bb),T]))
for _ in range(1500):
    rows.append(("B beta random shape","BETA.DIST",[b(random.uniform(0.70,0.96)),b(random.uniform(1.2,15.0)),b(random.uniform(0.05,1.0)),T]))
for _ in range(4001):
    rows.append(("C T.DIST.2T","T.DIST.2T",[b(random.uniform(0.2,4.0)),b(float(random.randint(1,30)))]))
for _ in range(600):
    x=b(random.uniform(0.2,4.0)); df=b(float(random.randint(1,30)))
    rows.append(("D T.DIST","T.DIST",[x,df,T])); rows.append(("D T.DIST.RT","T.DIST.RT",[x,df]))
    rows.append(("D TDIST","TDIST",[x,df,b(float(random.choice([1,2])))]))
for _ in range(750):
    f_=b(random.uniform(0.05,6.0)); d=float(random.randint(3,30)); s=float(random.choice([1,2]))
    rows.append(("E F.DIST d1 small","F.DIST",[f_,b(s),b(d),T])); rows.append(("E F.DIST.RT d1 small","F.DIST.RT",[f_,b(s),b(d)]))
    rows.append(("E F.DIST d2 small","F.DIST",[f_,b(d),b(s),T])); rows.append(("E F.DIST.RT d2 small","F.DIST.RT",[f_,b(d),b(s)]))
for _ in range(1000):
    n=random.randint(2,60); k=random.randint(0,n); p=random.uniform(0.02,0.98)
    rows.append(("F BINOM.DIST","BINOM.DIST",[b(float(k)),b(float(n)),b(p),T]))
for _ in range(600):
    f_=random.randint(0,40); s=random.randint(1,30); p=random.uniform(0.02,0.98)
    rows.append(("F NEGBINOM.DIST","NEGBINOM.DIST",[b(float(f_)),b(float(s)),b(p),T]))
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
        rep=ex.ask(fn,[[ boolean(a==T) if a in (T,Fl) else number(a) for a in rows[i][2]] for i in idx],echo_inputs=False)
        for i,a in zip(idx,rep["rows"]):
            ans[i]=a["bits"] if a.get("type")=="number" else "E:"+json.dumps(a,sort_keys=True)
        meta={"build":rep.get("excel_build"),"env":rep.get("env_id")}
    return ans,meta
if __name__=="__main__":
    step=sys.argv[1]
    if step in ("before","after"):
        v=engine("e13"+step); json.dump(v,open(W+"e13-%s.json"%step,"w")); print(step,len(v),Counter(x[:2]=="E:" for x in v))
    elif step=="freeze":
        bef=json.load(open(W+"e13-before.json")); aft=json.load(open(W+"e13-after.json"))
        txt=("E13 frozen 2026-11-28 (lb1 run 2): engine after = Horner c0..c18 binary64 + stored c19*exp(19 ln x). "
             "Prediction: group A (few-bit shapes) at least 99% exact after (before about 60%); C T.DIST.2T misses at most 1.5% "
             "(before about 10%); B random shapes about 94% (inexact apb+k/ap1+k rows not understood); D/E follow C; "
             "F BINOM/NEGBINOM: gains only on rows whose reduction ends in the unit twenty-term sum; no row that was exact before becomes wrong.")
        print("frozen sha256",freeze("e13",{"text":txt,"rows":rows,"before":bef,"after":aft}))
        print("changed by the fix:",Counter(g for (g,_,_),x,y in zip(rows,bef,aft) if x!=y))
    elif step=="ask":
        ans,meta=excel(); json.dump({"ans":ans,"meta":meta},open(W+"e13-excel.json","w"))
        bef=json.load(open(W+"e13-before.json")); aft=json.load(open(W+"e13-after.json"))
        tab=defaultdict(Counter)
        for (g,_,_),e,x,y in zip(rows,ans,bef,aft):
            tab[g]["n"]+=1; tab[g]["before ok"]+=(x==e); tab[g]["after ok"]+=(y==e)
            tab[g]["gained"]+=(x!=e and y==e); tab[g]["lost"]+=(x==e and y!=e)
        for g in sorted(tab): print("%-24s"%g,dict(tab[g]))
        print(meta)
