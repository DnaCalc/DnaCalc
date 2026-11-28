import json, math
from collections import Counter
from infer import *
S6=json.load(open(W+"e6-S.json"))
# state = exact Fraction value of s (may be 64-bit ext or 53-bit)
def steps(xx,s):
    p=xx*s
    pe=X(p); ps=S(pe)
    out={}
    out["A"]=S(X(1+ps))       # product stored, sum stored
    out["E"]=S(X(1+pe))       # product ext, sum stored
    out["B"]=X(1+ps)          # product stored, sum ext
    out["N"]=X(1+pe)          # product ext, sum ext
    return out
pat=Counter(); nos=0; tot=0; ex=[]
for xh,sc in list(S6.items()):
    if len(sc)!=1: continue
    xx=F(xh); target=F(sc[0]); tot+=1
    states={Fr(1):""}
    for k in range(19):
        new={}
        for s,ch in states.items():
            for nm,v in steps(xx,s).items():
                if k==18 and nm in "BN": v=S(v)   # final must be a double
                c=ch+nm
                # keep the choice string with the fewest non-A
                if v not in new or sum(1 for q in c if q!="A")<sum(1 for q in new[v] if q!="A"): new[v]=c
        # prune: cap states
        states=new
    if target in states:
        c=states[target]; key="".join(q if q!="A" else "." for q in c)
        pat[key[-4:]]+=1
        if len(ex)<25 and any(q in "BN" for q in c): ex.append((float(xx),key))
    else: nos+=1
print("rows",tot,"unsolved",nos)
print(pat.most_common(25))
for e in ex: print(e)
