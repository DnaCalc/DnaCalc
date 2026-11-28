"""Mid-k rows: offsets of Excel's S from the unified form, and block-structured candidates."""
import json, math, sys
from collections import Counter
from infer import *
from g1 import st
d=json.load(open(W+"e17.json"))
def coefs(a,bb,n):
    apb=st(a+bb); ap1=st(a+1); c=Fr(1); C=[c]
    for m in range(1,n):
        if m==1: num,den=apb,ap1
        else: num=st(st(apb+m)-1); den=st(st(ap1+m)-1)
        c=st(c*st(num/den)); C.append(c)
    return C
def horner(C,x,lo,hi):
    """sum_{i=lo}^{hi} C[i] x^(i-lo) by Horner in binary64"""
    s=C[hi]
    for m in range(hi-1,lo-1,-1): s=st(C[m]+st(x*s))
    return s
def P(x,m): return st(x**m)           # stand-in for exp(m ln x)
V={}
V["H0 unified"]=lambda C,x,n,k: st(horner(C,x,0,n-2)+st(C[n-1]*P(x,n-1)))
def h1(C,x,n,k):   # Horner 0..k-1 + term k via pow, then forward d-recurrence for k+1..n-1
    w=st(horner(C,x,0,k-1)+st(C[k]*P(x,k)))
    for i in range(k+1,n): w=st(w+st(C[i]*P(x,i)))
    return w
V["H1 head Horner+pow(k); tail forward pow terms"]=h1
def h2(C,x,n,k):   # head: Horner 0..k-1 + c_k P(k); tail: P(k+1)*Horner(k+1..n-2) + c_{n-1}P(n-1)
    head=st(horner(C,x,0,k-1)+st(C[k]*P(x,k)))
    if k+1<=n-2: tail=st(st(P(x,k+1)*horner(C,x,k+1,n-2))+st(C[n-1]*P(x,n-1)))
    else: tail=st(C[n-1]*P(x,n-1))
    return st(head+tail)
V["H2 two blocks each Horner+last"]=h2
def h3(C,x,n,k):   # Horner 0..k (max term inside), then tail terms forward
    w=horner(C,x,0,k)
    for i in range(k+1,n): w=st(w+st(C[i]*P(x,i)))
    return w
V["H3 Horner 0..k; tail forward"]=h3
def h4(C,x,n,k):   # forward for the increasing part (pow terms), Horner-like for the tail
    w=Fr(1)
    for i in range(1,k+1): w=st(w+st(C[i]*P(x,i)))
    if k+1<=n-2: w=st(w+st(P(x,k+1)*horner(C,x,k+1,n-2)))
    return st(w+st(C[n-1]*P(x,n-1)))
V["H4 head forward; tail Horner block + last"]=h4
def h5(C,x,n,k):   # unified but over n-1.. with k+1 as the split: Horner 0..k then + x^(k+1)*Horner(k+1..n-2) + last
    w=horner(C,x,0,k)
    if k+1<=n-2: w=st(w+st(P(x,k+1)*horner(C,x,k+1,n-2)))
    return st(w+st(C[n-1]*P(x,n-1)))
V["H5 Horner 0..k + tail block + last"]=h5
def h6(C,x,n,k):   # Horner 0..k-1 + c_k P(k) ; then Horner for the rest nested from top onto ... (tail first)
    tail=horner(C,x,k+1,n-1) if k+1<=n-1 else Fr(0)
    head=st(horner(C,x,0,k-1)+st(C[k]*P(x,k)))
    return st(head+st(P(x,k+1)*tail))
V["H6 head Horner+pow(k); tail P(k+1)*Horner(k+1..n-1)"]=h6
if __name__=="__main__":
    res=Counter(); offs=Counter(); n_=0
    for i,r in d.items():
        a,bb,x=F(r["a"]),F(r["b"]),F(r["x"]); n=r["n"]; k=r["k"]
        C=coefs(a,bb,n); n_+=1
        for nm,fn in V.items():
            v=H(fn(C,x,n,k))
            if v in r["S"]: res[nm]+=1
        h0=H(V["H0 unified"](C,x,n,k))
        offs[min((int(s,16)-int(h0,16) for s in r["S"]),key=abs)]+=1
    print("rows",n_)
    for k,v in res.most_common(): print("  %-55s %d"%(k,v))
    print("nearest Excel S minus H0:",sorted(offs.items()))
    print("n,k sample:",Counter((r["n"],r["k"]) for r in d.values()).most_common(12))
