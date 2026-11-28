"""Rounding rule of the additions apb+k and ap1+k (random a rows of E2)."""
import json, math, sys, itertools
from collections import Counter, defaultdict
from infer import *
from g1 import st
from g3 import evalA
d=json.load(open(W+"e2-S.json"))
rows=[(F(r[0]),F(r[1]),F(r[2]),r[3]) for r in d if r[1]!="3fefffffffffffff" and r[3]]
def rmode(q,mode,prec=53):
    """round positive Fraction q to prec bits under mode"""
    if mode=="exact": return q
    n,dn=q.numerator,q.denominator
    e=n.bit_length()-dn.bit_length()
    sh=e-prec
    def md(sh):
        if sh>=0: return divmod(n,dn<<sh)+(dn<<sh,)
        return divmod(n<<(-sh),dn)+(dn,)
    m,rem,den=md(sh)
    while m>=(1<<prec): sh+=1; m,rem,den=md(sh)
    while m<(1<<(prec-1)): sh-=1; m,rem,den=md(sh)
    if rem:
        if mode=="RNE": up=(2*rem>den) or (2*rem==den and (m&1))
        elif mode=="RHA": up=(2*rem>=den)
        elif mode=="RHZ": up=(2*rem>den)
        elif mode=="RZ": up=False
        elif mode=="RU": up=True
        elif mode=="RODD": up=(2*rem>den) or (2*rem==den and not (m&1))
        if up: m+=1
    return Fr(m)*(Fr(2)**sh)
MODES=["RNE","RHA","RHZ","RZ","RU","RODD","exact"]
def S_of(a,bb,x,nm,dm,am="RNE"):
    apb=rmode(a+bb,am); ap1=rmode(a+1,am)
    c=Fr(1); C=[c]
    for k in range(19):
        r=st(rmode(apb+k,nm)/rmode(ap1+k,dm)); c=st(c*r); C.append(c)
    return evalA(C,x)
if __name__=="__main__":
    res=Counter()
    for a,bb,x,sc in rows:
        seen={}
        for nm,dm in itertools.product(MODES,MODES):
            v=H(S_of(a,bb,x,nm,dm))
            if v in sc: res[(nm,dm)]+=1
    print("rows",len(rows))
    for k,v in res.most_common(): print("  num %-6s den %-6s %d"%(k+(v,)))
