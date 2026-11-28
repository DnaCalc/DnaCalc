import json, math, struct, random
from lbt import f, b
rows=json.load(open(W+"e1-S.json")) if False else json.load(open("/home/koderbot/codex-runs/lb1/w/e1-S.json"))
data=[(f(z),set(f(c) for c in sc)) for z,sc,so in rows if sc]
A=12.5;B=0.5
def nxt(v,k):
    u=struct.unpack(">q",struct.pack(">d",v))[0]+k
    return struct.unpack(">d",struct.pack(">q",u))[0]
def m1():
    c=1.0; out=[1.0]
    for m in range(1,20):
        k=m-1; c=c*((A+B+k)/(A+1+k)); out.append(c)
    return out
def score(cf,final_fma=True):
    ok=0
    for x,cs in data:
        s=cf[19]
        for m in range(18,0,-1): s=cf[m]+x*s
        s=math.fma(x,s,cf[0]) if final_fma else cf[0]+x*s
        if s in cs: ok+=1
    return ok
cf=m1()
print("rows",len(data),"M1 Horner: fma-final",score(cf,True),"plain",score(cf,False))
# coordinate search over +-2 ulp per coefficient
best=score(cf,True); improved=True; passes=0
while improved and passes<6:
    improved=False; passes+=1
    for m in range(1,20):
        base=cf[m]; cand=[(best,0)]
        for k in (-2,-1,1,2):
            cf[m]=nxt(base,k); cand.append((score(cf,True),k))
        sc,k=max(cand)
        cf[m]=nxt(base,k) if k else base
        if sc>best: best=sc; improved=True
    print("pass",passes,"best",best)
ref=m1()
print("offsets vs M1 (ulps):",[int((struct.unpack('>q',struct.pack('>d',c))[0]-struct.unpack('>q',struct.pack('>d',r))[0])) for c,r in zip(cf,ref)])
json.dump([b(c) for c in cf],open("/home/koderbot/codex-runs/lb1/w/e9-coef.json","w"))
