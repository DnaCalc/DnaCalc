"""Candidate programs for the 20-step bup sum S(a,b,x). Exact x87 emulation."""
from lbt import *
from fractions import Fraction as Fr
ONE=Fr(1)
def prog(a,b,x,n=20,**o):
    """Family A: d = ((apb+l)/(ap1+l))*x*d ; w += d.  Options:
       st_apb: store a+b, a+1 ; st_num: store (apb+l),(ap1+l); st_ratio; st_rx (ratio*x); st_d; st_w
       assoc: 'rx_d' ((r*x)*d), 'r_xd' (r*(x*d)), 'rd_x' ((r*d)*x), 'num_first' (((apb+l)*x*d)/(ap1+l)), 'dx_r' ((d*x)*r)
    """
    g=lambda k,dflt: o.get(k,dflt)
    apb=X(a+b); ap1=X(a+1)
    if g('st_apb',True): apb=S(apb); ap1=S(ap1)
    d=ONE; w=ONE
    assoc=g('assoc','rx_d')
    for i in range(1,n):
        l=Fr(i-1)
        num=X(apb+l); den=X(ap1+l)
        if g('st_num',False): num=S(num); den=S(den)
        if assoc=='num_first':
            t=X(num*x); 
            if g('st_rx',False): t=S(t)
            t=X(t*d); t=X(t/den)
        elif assoc=='numd_first':
            t=X(num*d); t=X(t*x); t=X(t/den)
        else:
            r=X(num/den)
            if g('st_ratio',False): r=S(r)
            if assoc=='rx_d':
                t=X(r*x)
                if g('st_rx',False): t=S(t)
                t=X(t*d)
            elif assoc=='r_xd':
                t=X(x*d)
                if g('st_rx',False): t=S(t)
                t=X(r*t)
            elif assoc=='rd_x':
                t=X(r*d)
                if g('st_rx',False): t=S(t)
                t=X(t*x)
        d=S(t) if g('st_d',True) else t
        w=X(w+d)
        if g('st_w',True): w=S(w)
    return S(w)

def progB(a,b,x,n=20,**o):
    """Family B: separate coefficient c and power p."""
    g=lambda k,dflt: o.get(k,dflt)
    apb=S(X(a+b)); ap1=S(X(a+1))
    c=ONE;p=ONE;w=ONE
    for m in range(1,n):
        k=Fr(m-1)
        num=X(apb+k); den=X(ap1+k)
        if g('st_num',True): num=S(num); den=S(den)
        r=X(num/den)
        if g('st_ratio',True): r=S(r)
        c=X(c*r)
        if g('st_c',True): c=S(c)
        p=X(p*x)
        if g('st_p',False): p=S(p)
        t=X(c*p)
        if g('st_t',False): t=S(t)
        w=X(w+t)
        if g('st_w',False): w=S(w)
    return S(w)

def progH(a,b,x,n=20,**o):
    """Family D: backward Horner s = 1 + r_k*x*s for k=n-2..0."""
    g=lambda k,dflt: o.get(k,dflt)
    apb=S(X(a+b)); ap1=S(X(a+1))
    s=ONE
    for k in range(n-2,-1,-1):
        kk=Fr(k)
        num=X(apb+kk); den=X(ap1+kk)
        r=X(num/den)
        if g('st_ratio',False): r=S(r)
        if g('assoc','rx_s')=='rx_s': t=X(X(r*x)*s)
        elif g('assoc','rx_s')=='r_xs': t=X(r*X(x*s))
        elif g('assoc','rx_s')=='num': t=X(X(X(num*x)*s)/den)
        if g('st_t',False): t=S(t)
        s=X(1+t)
        if g('st_s',True): s=S(s)
    return S(s)
