import json, sys
from collections import defaultdict
from lbt import *
def run_variants(cases, tag="sv"):
    """cases: list of (a_hex,b_hex,x_hex). returns names, matrix rows of S hex"""
    inp=W+tag+".in"; outp=W+tag+".out"
    open(inp,"w").write("\n".join(" ".join(c) for c in cases)+"\n")
    if os.path.exists(outp): os.remove(outp)
    r=subprocess.run([W+"run2.sh","lb1_sum_variants",inp,outp],capture_output=True,text=True)
    if not os.path.exists(outp): raise RuntimeError(r.stdout+r.stderr)
    L=open(outp).read().split("\n")
    names=L[0].split()
    return names,[l.split() for l in L[1:] if l]
if __name__=="__main__":
    e1=json.load(open(W+"e1-S.json"))
    e2=json.load(open(W+"e2-S.json"))
    cases=[];cands=[];grp=[]
    for z,sc,so in e1:
        cases.append((b(12.5),b(0.5),z)); cands.append(set(sc)); grp.append("E1")
    for ah,bh,xh,sc,_ in e2:
        if not sc: continue
        cases.append((ah,bh,xh)); cands.append(set(sc)); grp.append("E2 x%s b%s"%(f(xh),f(bh)))
    names,M=run_variants(cases)
    gl=sorted(set(grp))
    tot=defaultdict(lambda: defaultdict(int))
    for row,c,g in zip(M,cands,grp):
        for nm,v in zip(names,row):
            if v in c: tot[nm][g]+=1
    res=sorted(((sum(tot[nm].values()),nm,[tot[nm][g] for g in gl]) for nm in names),reverse=True)
    print(gl, [grp.count(g) for g in gl])
    for r in res[:30]: print(r)
