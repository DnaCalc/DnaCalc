from lbt import *
from fractions import Fraction as Fr
x=Fr(7,8)
n=20
# powers
pw_exact=[x**m for m in range(n)]
pw_dbl=[Fr(1)]
for m in range(1,n): pw_dbl.append(S(X(pw_dbl[-1]*x)))
pw_ext=[Fr(1)]
for m in range(1,n): pw_ext.append(X(pw_ext[-1]*x))
print("dbl powers exact?",[m for m in range(n) if pw_dbl[m]!=pw_exact[m]], "ext:",[m for m in range(n) if pw_ext[m]!=pw_exact[m]])
def fwd(p,st=True):
    w=Fr(1)
    for m in range(1,n):
        w=X(w+p[m])
        if st: w=S(w)
    return H(w)
def bwd(p,st=True):
    w=p[n-1]
    for m in range(n-2,-1,-1):
        w=X(w+p[m])
        if st: w=S(w)
    return H(w)
def horner(st=True):
    s=Fr(1)
    for k in range(n-1):
        s=X(1+X(x*s))
        if st: s=S(s)
    return H(s)
def horner2():
    s=Fr(1)
    for k in range(n-1):
        s=S(X(1+S(X(x*s))))
    return H(s)
print("exact",H(sum(pw_exact)))
print("fwd stored, dbl pw",fwd(pw_dbl),"ext pw",fwd(pw_ext))
print("fwd ext",fwd(pw_ext,False))
print("bwd stored dbl pw",bwd(pw_dbl),"ext pw",bwd(pw_ext))
print("horner stored",horner(),"horner both stored",horner2(),"horner ext",horner(False))
