import json, math
from collections import Counter, defaultdict
from lbt import *
from fractions import Fraction as Fr
d=json.load(open(W+"e2.json"))
def nxt(h,k): return "%016x"%(int(h,16)+k)
def add_st(wh,ph): return H(X(F(wh)+F(ph)))
def mul_st(ah,bh): return H(X(F(ah)*F(bh)))
def wc(t,p):
    w0=H(F(t)-F(p))
    return [nxt(w0,k) for k in range(-6,7) if add_st(nxt(w0,k),p)==t]
def scands(first,wset):
    out=set()
    for w in wset:
        s0=H(F(w)/F(first))
        for k in range(-3,4):
            if mul_st(first,nxt(s0,k))==w: out.add(nxt(s0,k))
    return out
def strue(a,b,x,n=20):
    c=Fr(1);p=Fr(1);s=Fr(1)
    for m in range(1,n):
        c*= (a+b+m-1)/(a+1+m-1); p*=x; s+=c*p
    return s
out=[];stat=defaultdict(Counter)
for (ah,bh,xh),t,p,dd,o in zip(d["cases"],d["T"],d["P"],d["D"],d["ours"]):
    x=F(xh);a=F(ah);bb=F(bh);y=1-x
    scale=S(X(S(X(x*y))/a)); first=H(X(scale*F(dd)))
    assert first==o[3] or dd!=o[0]
    sc=sorted(scands(first,wc(t,p)))
    st=strue(a,bb,x)
    key=(xh,bh)
    if not sc: stat[key]["unreach"]+=1; out.append((ah,bh,xh,[],None)); continue
    u=Fr(2)**(math.frexp(float(F(sc[0])))[1]-53)
    lo=float((F(sc[0])-st)/u); hi=float((F(sc[-1])-st)/u)
    stat[key]["n"]+=1
    stat[key]["cr_in" if H(st) in sc else "cr_out"]+=1
    stat[key]["ours_in" if o[4] in sc else "ours_out"]+=1
    out.append((ah,bh,xh,sc,(lo,hi)))
json.dump(out,open(W+"e2-S.json","w"))
for k in stat: print(f(k[0]),f(k[1]),dict(stat[k]))
# b=1-2^-53, x=.75: list distinct S candidate sets
for xh in [b(0.75),b(0.875)]:
    cs=Counter(tuple(r[3]) for r in out if r[1]=="3fefffffffffffff" and r[2]==xh)
    print("x",f(xh),"exact S",H(strue(Fr(2),Fr(1),F(xh))),"cand sets:",cs.most_common(6))
