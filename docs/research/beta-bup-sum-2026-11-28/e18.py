"""E18: fresh rows for the final rule (Horner up to the largest term, forward after). Frozen before asking.
Groups: b > 1 with r < 1 (two readings frozen), largest term mid-loop, and a general mix."""
import json, random, sys, os, subprocess
from collections import Counter, defaultdict
from lbt import *
random.seed(20261128_18)
T="T"
def bup_info(o):
    rec=o[1:]; calls=[rec[j:j+7] for j in range(0,len(rec),7)]
    big=[c for c in calls if len(c)==7 and f(c[1])>1.0]
    if not big: return None
    a,b_,x,y,n,first,S=big[0]
    fa,fb,fx,fy=f(a),f(b_),f(x),f(y); n_=int(f(n))
    r=(fb-1)*fx/fy-fa if fy>1e-4 else 1e9
    return dict(a=a,b=b_,x=x,n=n_,r=r,S=S)
def gen():
    cand=[]
    for _ in range(30000):
        a=random.uniform(1.01,1.8); bb=random.uniform(3.2,20); x=random.uniform(0.03,0.6)
        cand.append(("BETA.DIST",[b(x),b(a),b(bb),T]))
    for _ in range(12000):
        a=random.uniform(1.5,30); bb=random.uniform(3.2,39); x=random.uniform(0.02,0.98)
        cand.append(("BETA.DIST",[b(x),b(a),b(bb),T]))
    os.environ.pop("LB1_S_OFFSET",None)
    out=rust(["callx %s %s"%(fn," ".join(args)) for fn,args in cand],"e18c")
    lt1=[];mid=[]
    for (fn,args),o in zip(cand,out):
        inf=bup_info(o)
        if not inf or inf["n"]<3: continue
        if inf["r"]<1 and len(lt1)<1500: lt1.append(("r<1",fn,args,inf))
        elif 1<=inf["r"]<inf["n"]-1 and inf["n"]>=4 and len(mid)<1500: mid.append(("mid",fn,args,inf))
    rows=lt1+mid
    for _ in range(1000):
        n=random.randint(2,200); k=random.randint(0,n); p=random.uniform(0.02,0.98)
        rows.append(("BINOM.DIST","BINOM.DIST",[b(float(k)),b(float(n)),b(p),T],None))
    for _ in range(600):
        rows.append(("NEGBINOM.DIST","NEGBINOM.DIST",[b(float(random.randint(0,80))),b(float(random.randint(1,40))),b(random.uniform(0.02,0.98)),T],None))
    for _ in range(800):
        f_=b(random.uniform(0.05,6.0)); d1=b(float(random.randint(1,80))); d2=b(float(random.randint(1,80)))
        rows.append(("F.DIST","F.DIST",[f_,d1,d2,T],None)); rows.append(("F.DIST.RT","F.DIST.RT",[f_,d1,d2],None))
    for _ in range(1500):
        rows.append(("BETA.DIST any shape","BETA.DIST",[b(random.uniform(0.02,0.98)),b(random.uniform(0.05,40)),b(random.uniform(0.05,40)),T],None))
    for _ in range(1000):
        rows.append(("T.DIST.2T","T.DIST.2T",[b(random.uniform(0.2,4.0)),b(float(random.randint(1,60)))],None))
    return rows
if __name__=="__main__":
    step=sys.argv[1]
    if step=="engine":
        rows=gen()
        os.environ.pop("LB1_S_OFFSET",None)
        cur=[o[0] for o in rust(["call %s %s"%(fn," ".join(args)) for _,fn,args,_ in rows],"e18")]
        # alternative for r<1 rows: Horner up to n-2 (as for b <= 1); offsets via the split routine
        lt=[i for i,r in enumerate(rows) if r[0]=="r<1"]
        inp=W+"ss.in"; outp=W+"ss.out"
        open(inp,"w").write("\n".join("%s %s %s %d %d"%(rows[i][3]["a"],rows[i][3]["b"],rows[i][3]["x"],rows[i][3]["n"],rows[i][3]["n"]-1) for i in lt)+"\n")
        if os.path.exists(outp): os.remove(outp)
        subprocess.run([W+"run2.sh","lb1_sum_split",inp,outp],capture_output=True,text=True)
        altS=[l.split()[0] for l in open(outp)]
        alt=list(cur); byoff=defaultdict(list)
        for i,s in zip(lt,altS): byoff[int(s,16)-int(rows[i][3]["S"],16)].append(i)
        for off,idx in byoff.items():
            if off==0: continue
            os.environ["LB1_S_OFFSET"]=str(off)
            o=rust(["call %s %s"%(rows[i][1]," ".join(rows[i][2])) for i in idx],"e18a")
            for i,v in zip(idx,o): alt[i]=v[0]
        os.environ.pop("LB1_S_OFFSET",None)
        txt=("E18 frozen 2026-11-28 (lb1 run 2): final rule in the engine: Horner in binary64 over the terms up to TOMS's index of the "
             "largest term (n-2 for b <= 1 or r >= n-1; trunc(r) inside; 0 when r < 1), later terms forward as stored c_i*exp(i ln x). "
             "Prediction: mid group at least 98% exact; general groups at least 97% exact (BINOM.DIST.RANGE not asked); "
             "r<1 group: the engine's reading (top = 0, all terms forward) beats the alternative (top = n-2) on rows where they differ; "
             "I hold this at 2 to 1 only: TOMS sends r < 1 to its second loop, but b <= 1 shows Excel does not follow TOMS there.")
        print("frozen sha256",freeze("e18",{"text":txt,"rows":[(g,fn,args) for g,fn,args,_ in rows],"engine":cur,"alt_r_lt_1":alt}))
        json.dump({"rows":rows,"cur":cur,"alt":alt},open(W+"e18-engine.json","w"))
        print(Counter(r[0] for r in rows)); print("r<1 rows where the readings differ:",sum(1 for i in lt if cur[i]!=alt[i]),"of",len(lt))
    elif step=="ask":
        d=json.load(open(W+"e18-engine.json")); rows=d["rows"]; cur=d["cur"]; alt=d["alt"]
        byfn=defaultdict(list)
        for i,(_,fn,args,_) in enumerate(rows): byfn[fn].append(i)
        ans=[None]*len(rows)
        from client import Client, number, boolean
        ex=Client()
        for fn,idx in byfn.items():
            rep=ex.ask(fn,[[boolean(True) if a==T else number(a) for a in rows[i][2]] for i in idx],echo_inputs=False)
            for i,a in zip(idx,rep["rows"]): ans[i]=a["bits"] if a.get("type")=="number" else "E:"+json.dumps(a,sort_keys=True)
            meta={"build":rep.get("excel_build"),"env":rep.get("env_id")}
        json.dump({"ans":ans,"meta":meta},open(W+"e18-excel.json","w"))
        tab=defaultdict(Counter)
        for (g,_,_,_),e,x,y in zip(rows,ans,cur,alt):
            tab[g]["n"]+=1; tab[g]["engine ok"]+=(x==e)
            if g=="r<1":
                tab[g]["alt ok"]+=(y==e); tab[g]["differ"]+=(x!=y); tab[g]["engine wins"]+=(x!=y and x==e); tab[g]["alt wins"]+=(x!=y and y==e)
        for g in sorted(tab): print("%-22s"%g,dict(tab[g]))
        print(meta)
