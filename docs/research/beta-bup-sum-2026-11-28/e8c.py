import json, math, itertools
from collections import Counter, defaultdict
from infer import *
data=json.load(open(W+"e8.json"))
js=[53,52,51,50,49,48,47,46,45,44,42,40,36,30,20,10,3,2,1]
def st(q): return S(X(q))
FORMS={
 "r*(x*s)":      lambda x,s,num,den: st(st(num/den)*st(x*s)),
 "(r*x)*s":      lambda x,s,num,den: st(st(st(num/den)*x)*s),
 "(r*s)*x":      lambda x,s,num,den: st(st(st(num/den)*s)*x),
 "(x*s)/q":      lambda x,s,num,den: st(st(x*s)/st(den/num)),
 "(x/q)*s":      lambda x,s,num,den: st(st(x/st(den/num))*s),
 "(s/q)*x":      lambda x,s,num,den: st(st(s/st(den/num))*x),
 "((x*s)*num)/den": lambda x,s,num,den: st(st(st(x*s)*num)/den),
 "((x*s)/den)*num": lambda x,s,num,den: st(st(st(x*s)/den)*num),
 "((x*num)*s)/den": lambda x,s,num,den: st(st(st(x*num)*s)/den),
 "((x*num)/den)*s": lambda x,s,num,den: st(st(st(x*num)/den)*s),
 "((s*num)/den)*x": lambda x,s,num,den: st(st(st(s*num)/den)*x),
 "((s*num)*x)/den": lambda x,s,num,den: st(st(st(s*num)*x)/den),
 "((x*s)*num)*rd":  lambda x,s,num,den: st(st(st(x*s)*num)*st(1/den)),
 "(x*s)*(num*rd)":  lambda x,s,num,den: st(st(x*s)*st(num*st(1/den))),
 "((x*s)*rd)*num":  lambda x,s,num,den: st(st(st(x*s)*st(1/den))*num),
 "((s/den)*num)*x": lambda x,s,num,den: st(st(st(s/den)*num)*x),
 "((x/den)*num)*s": lambda x,s,num,den: st(st(st(x/den)*num)*s),
 "((x/den)*s)*num": lambda x,s,num,den: st(st(st(x/den)*s)*num),
 "((s/den)*x)*num": lambda x,s,num,den: st(st(st(s/den)*x)*num),
}
def prog(a,bb,x,form,n=20):
    apb=st(a+bb); ap1=st(a+1); s=Fr(1)
    f_=FORMS[form]
    for k in range(n-2,-1,-1):
        num=st(apb+k); den=st(ap1+k)
        s=st(1+f_(x,s,num,den))
    return H(s)
score=Counter(); byj=defaultdict(Counter)
for (ah,bh,xh,sc),j in data:
    if not sc: continue
    for fm in FORMS:
        if prog(F(ah),F(bh),F(xh),fm) in sc: score[fm]+=1; byj[j][fm]+=1
for fm,v in score.most_common(): print("%-18s %3d  by j: %s"%(fm,v,[byj[j][fm] for j in js]))
