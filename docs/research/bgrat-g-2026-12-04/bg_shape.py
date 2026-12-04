import json,struct,collections,sys
f=lambda h: struct.unpack('>d',bytes.fromhex(h))[0]
res=json.load(open(f'res_{sys.argv[1]}.json'))
g=collections.defaultdict(list)
for r in res:
    base=int(r[4],16); mant=1+(base&((1<<52)-1))/2**52
    d=int(r[3]); g[(r[1],r[2])].append((d/mant, r[6]!=0, r[6]))   # delta in units at mantissa 1 (relative 2^-63)
out=[]
bad=0; tot=0
for (a,b),v in sorted(g.items(), key=lambda kv:(f(kv[0][1]),f(kv[0][0]))):
    # epsilon e (in mantissa-1 units): row flips iff (d>0 and e>=d) or (d<0 and e<=d)
    # find e minimizing violations
    cands=sorted(set([0.0]+[d for d,_,_ in v]+[d+1e-9 for d,_,_ in v]+[d-1e-9 for d,_,_ in v]))
    best=None
    for e in cands:
        viol=sum(1 for d,fl,_ in v if ((d>0 and e>=d) or (d<0 and e<=d))!=fl)
        if best is None or viol<best[0] or (viol==best[0] and abs(e)<abs(best[1])): best=(viol,e)
    # interval of e with min violations
    es=[e for e in cands if sum(1 for d,fl,_ in v if ((d>0 and e>=d) or (d<0 and e<=d))!=fl)==best[0]]
    lo,hi=min(es),max(es)
    tot+=len(v); bad+=best[0]
    out.append((f(a),f(b),lo,hi,best[0],len(v),a,b))
    print("a %8.4f b %.4f  eps in [%7.2f, %7.2f] units  viol %d/%d  flips %d"%(f(a),f(b),lo,hi,best[0],len(v),sum(fl for _,fl,_ in v)))
print("total violations",bad,"/",tot, " (base model: flips",sum(1 for r in res if r[6]!=0),")")
json.dump(out,open(f'shape_eps_{sys.argv[1]}.json','w'))
