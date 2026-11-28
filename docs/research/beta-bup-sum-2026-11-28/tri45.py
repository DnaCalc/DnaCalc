import csv, json, math, subprocess, os, sys
from collections import Counter, defaultdict
from lbt import *
WR="/home/koderbot/projects/DnaCalc/DnaCalc-lb1/crates/calc-func/witness-reference/"
BIN="/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/debug/deps/calc_func-f2de05ca6efa70f0"
def run_bin(lines,tag):
    inp=W+tag+".in"; outp=W+tag+".out"
    open(inp,"w").write("\n".join(lines)+"\n")
    if os.path.exists(outp): os.remove(outp)
    subprocess.run([BIN,"--ignored","lb1_scratch_probe"],env=dict(os.environ,SCRATCH_IN=inp,SCRATCH_OUT=outp),capture_output=True)
    return [l.split() for l in open(outp)]
def arm(a,b,x,y):
    if a==0.5 and b==0.5: return "arcsine"
    if b==1.0: return "unit-b"
    if a==1.0: return "unit-a"
    if min(a,b)<=1.0:
        a0,b0,x0,y0=a,b,x,y
        if x>0.5: a0,b0,x0,y0=b,a,y,x
        if max(a0,b0)>1.0:
            if b0<=1.0: return "bpser"
            if x0>=0.3: return "bpser_sym"
            if x0<0.1:
                if (x0*b0)**a0<=0.7: return "bpser"
                return "bgrat_150" if b0>15 else "bup_140(20-step)"
            return "bgrat_150" if b0>15 else "bup_140(20-step)"
        if a0>=min(0.2,b0): return "bpser"
        if x0**a0<=0.9: return "bpser"
        if x0>=0.3: return "bpser_sym"
        return "bup_140(20-step)"
    lam=(a+b)*y-b if a>=b else a-(a+b)*x
    a0,b0,x0,y0=a,b,x,y
    if lam<0: a0,b0,x0,y0=b,a,y,x; lam=-lam
    if b0<40 and b0*x0<=0.7: return "bpser"
    if b0<40:
        n=int(b0); 
        if b0==n: n-=1
        if x0<=0.7: return "bup_160(n=%d)+bpser"%n
        return "bup_160(n=%d)+%sbgrat"%(n,"20-step+" if a0<=15 else "")
    if min(a0,b0)>1e4 and lam<=0.03*min(a0,b0): return "basym"
    return "bfrac"
def rows(fn):
    out=[]
    for r in csv.DictReader(open(WR+fn+".tsv"),delimiter="\t"):
        out.append(r)
    return out

def num(a):
    if isinstance(a,bool): return 1.0 if a else 0.0
    if isinstance(a,str) and a.startswith("0x"): return f(a[2:])
    return None
def triage(fn,mapper):
    rs=[r for r in rows(fn) if r["class"]=="ours-wrong"]
    sel=[];lines=[];skipped=0
    for r in rs:
        v=[num(a) for a in json.loads(r["args"])]
        if any(q is None for q in v): skipped+=1; continue
        m=mapper(v)
        if m is None: skipped+=1; continue
        a_,b_,x_,y_,which=m
        sel.append((r,a_,b_,x_,y_,which)); lines.append(f"bratio {b(a_)} {b(b_)} {b(x_)} {b(y_)}")
    outs=run_bin(lines,"tri") if lines else []
    c=Counter()
    for (r,a_,b_,x_,y_,which),o in zip(sel,outs):
        ar=arm(a_,b_,x_,y_)
        now=o[which]
        d=abs(int(now,16)-int(r["excel"][2:],16))
        st="now-exact" if d==0 else ("still-differs %s"%("1-3u" if d<=3 else (">3u")))
        c[(ar,st)]+=1
    print(fn,"ours-wrong rows:",len(rs),"triaged (cumulative, numeric):",len(sel),"other:",skipped)
    for k,v in sorted(c.items()): print("   %-34s %-22s %d"%(k[0],k[1],v))
def m_binom(v):
    k,n,p,cum=v
    if cum==0.0: return None
    k=math.floor(k); n=math.floor(n)
    if not (0<p<1) or k>=n or k<0: return None
    return (k+1.0,n-k,p,1.0-p,1)
def m_negbinom(v):
    fl,s,p,cum=v
    if cum==0.0: return None
    fl=math.floor(fl); s=math.floor(s)
    if not (0<p<1): return None
    return (s,fl+1.0,p,1.0-p,0)
def f_pair(x,d1,d2):
    n=d1*x
    if n<=0 or n==float("inf"): return None
    num_,den=(n,d2) if n>=d2 else (d2,n)
    r=num_/den; op=1.0+r; small=1.0/op; large=r/op
    if n>=d2: return (d2/2,d1/2,small,large,"ge")
    return (d1/2,d2/2,small,large,"lt")
def m_fdist(v):
    x,d1,d2,cum=v
    if cum==0.0: return None
    d1=math.floor(d1); d2=math.floor(d2)
    p=f_pair(x,d1,d2)
    if p is None: return None
    a_,b_,s_,l_,side=p
    # f_tails returns (right,left): n>=d2: bratio -> (right,left) = (w,w1); else (left,right)=(w,w1)
    return (a_,b_,s_,l_, 1 if side=="ge" else 0)     # left tail
def m_frt(v):
    x,d1,d2=v
    d1=math.floor(d1); d2=math.floor(d2)
    p=f_pair(x,d1,d2)
    if p is None: return None
    a_,b_,s_,l_,side=p
    return (a_,b_,s_,l_, 0 if side=="ge" else 1)     # right tail
triage("BINOM.DIST",m_binom); triage("BINOMDIST",m_binom); triage("NEGBINOM.DIST",m_negbinom)
triage("F.DIST",m_fdist); triage("F.DIST.RT",m_frt); triage("FDIST",m_frt)
