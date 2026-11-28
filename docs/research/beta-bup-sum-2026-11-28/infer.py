"""Shared inference: from Excel T, P, D for (a,b,x) get candidate S sets."""
import math
from lbt import *
from fractions import Fraction as Fr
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
def first_of(ah,xh,dh,yh=None):
    x=F(xh);a=F(ah);y=(1-x) if yh is None else F(yh)
    scale=S(X(S(X(x*y))/a)); return H(X(scale*F(dh)))
def strue(a,b,x,n=20):
    c=Fr(1);p=Fr(1);s=Fr(1)
    for m in range(1,n):
        c*= (a+b+m-1)/(a+1+m-1); p*=x; s+=c*p
    return s
def collect(cases):
    """cases: list of (a,b,x) floats. Asks Excel T,P,D; returns list of (ah,bh,xh,sorted cands)"""
    one=b(1.0); zero=b(0.0)
    T=ask("BETA.DIST",[(b(x),b(a),b(bb),one) for a,bb,x in cases])
    P=ask("BETA.DIST",[(b(x),b(a+20),b(bb),one) for a,bb,x in cases])
    D=ask("BETA.DIST",[(b(x),b(a),b(bb),zero) for a,bb,x in cases])
    out=[]
    for (a,bb,x),t,p,d in zip(cases,T,P,D):
        fi=first_of(b(a),b(x),d)
        out.append((b(a),b(bb),b(x),sorted(scands(fi,wc(t,p)))))
    return out
def err_ulp(sc,a,b_,x):
    st=strue(F(a),F(b_),F(x))
    u=Fr(2)**(math.frexp(float(F(sc[0])))[1]-53)
    return float((F(sc[0])-st)/u), float((F(sc[-1])-st)/u)
