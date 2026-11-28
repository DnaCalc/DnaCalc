import json, sys
from collections import defaultdict
from lbt import *
def run_a(cases, tag="sa"):
    inp=W+tag+".in"; outp=W+tag+".out"
    open(inp,"w").write("\n".join(" ".join(c) for c in cases)+"\n")
    if os.path.exists(outp): os.remove(outp)
    r=subprocess.run([W+"run2.sh","lb1_sum_a",inp,outp],capture_output=True,text=True)
    if not os.path.exists(outp): raise RuntimeError(r.stdout+r.stderr)
    L=open(outp).read().split("\n")
    return L[0].split(),[l.split() for l in L[1:] if l]
if __name__=="__main__":
    e1=json.load(open(W+"e1-S.json")); e2=json.load(open(W+"e2-S.json")); S6=json.load(open(W+"e6-S.json"))
    d8=json.load(open(W+"e8.json")); d12=json.load(open(W+"e12.json"))
    cases=[];cands=[];grp=[]
    for z,sc,so in e1:
        cases.append((b(12.5),b(0.5),z)); cands.append(set(sc)); grp.append("E1 a=12.5 b=.5")
    for ah,bh,xh,sc,_ in e2:
        if not sc: continue
        cases.append((ah,bh,xh)); cands.append(set(sc)); grp.append("E2 unit" if bh=="3fefffffffffffff" else "E2 b<1")
    for xh,sc in S6.items():
        if len(sc)!=1: continue
        cases.append((b(7.25),"3fefffffffffffff",xh)); cands.append(set(sc)); grp.append("E6 unit")
    for r in d8:
        if r[0][3]: cases.append(tuple(r[0][:3])); cands.append(set(r[0][3])); grp.append("E8 ladder")
    for r in d12:
        if r[0][3]: cases.append(tuple(r[0][:3])); cands.append(set(r[0][3])); grp.append("E12 ties")
    names,M=run_a(cases)
    gl=sorted(set(grp)); tot=defaultdict(lambda: defaultdict(int))
    for row,c,g in zip(M,cands,grp):
        for nm,v in zip(names,row):
            if v in c: tot[nm][g]+=1
    print("%-12s"%"", " ".join("%-15s"%g for g in gl)); print("%-12s"%"rows", " ".join("%-15d"%grp.count(g) for g in gl))
    for nm in names: print("%-12s"%nm, " ".join("%-15d"%tot[nm][g] for g in gl), sum(tot[nm].values()))
