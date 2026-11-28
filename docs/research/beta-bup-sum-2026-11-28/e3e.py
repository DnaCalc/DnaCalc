import json, math, itertools
from infer import *
S3=json.load(open(W+"e3-S.json"))
def rnd(q,prec,mode):
    """round positive Fraction q to prec bits with mode"""
    if mode=="ext": return X(q)
    if q==0: return q
    n,d=q.numerator,q.denominator
    e=n.bit_length()-d.bit_length()
    sh=e-prec
    def md(sh):
        if sh>=0: return divmod(n,d<<sh)
        return divmod(n<<(-sh),d)
    m,rem=md(sh)
    den=(d<<sh) if sh>=0 else d
    while m>=(1<<prec):
        sh+=1; m,rem=md(sh); den=(d<<sh) if sh>=0 else d
    while m<(1<<(prec-1)):
        sh-=1; m,rem=md(sh); den=(d<<sh) if sh>=0 else d
    if mode=="rne":
        if 2*rem>den or (2*rem==den and (m&1)): m+=1
    elif mode=="chop": pass
    elif mode=="up":
        if rem>0: m+=1
    elif mode=="away":
        if 2*rem>=den: m+=1
    elif mode=="tz":
        if 2*rem>den: m+=1
    return Fr(m)*(Fr(2)**sh)
rows=[(F(xh),sc[0]) for xh,sc in S3.items() if f(xh)<0.9 and len(sc)==1]
modes_t=["rne","chop","up","away","tz","ext"]; modes_s=["rne","chop","up","away","tz"]
res=[]
for mt,ms in itertools.product(modes_t,modes_s):
    ok=0
    for x,se in rows:
        s=Fr(1)
        for k in range(19):
            t=rnd(x*s,53,mt); s=rnd(1+t,53,ms)
        if H(s)==se: ok+=1
    res.append((ok,mt,ms))
res.sort(reverse=True)
print(len(rows)); 
for r in res: print(r)
