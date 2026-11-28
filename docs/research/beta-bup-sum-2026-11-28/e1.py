import random, json
from lbt import *
random.seed(101)
A=12.5; Bs=0.5
zs=[random.uniform(0.70,0.96) for _ in range(2000)]
rows=[]
lines=[]
for z in zs:
    y=1.0-z
    lines.append(f"bup140 {b(A)} {b(Bs)} {b(z)} {b(y)}")
ours=rust(lines,"e1")
# also our public route for P (a=32.5) and pdf
lines2=[f"beta {b(z)} {b(A+20)} {b(Bs)}" for z in zs]
ours2=rust(lines2,"e1b")
lines3=[f"beta {b(z)} {b(A)} {b(Bs)}" for z in zs]
ours3=rust(lines3,"e1c")
pred={"T":[o[8] for o in ours],"P":[o[0] for o in ours2],"D":[o[1] for o in ours3],
      "text":"P1: P (bgrat alone, a=32.5) >=97% exact; P2: pdf >=90% exact; P3: T ~37% mismatch and the inferred w differs from ours on mismatch rows (fault in bup w)."}
print("frozen sha256", freeze("e1",pred))
one=b(1.0); zero=b(0.0)
T=ask("BETA.DIST",[(b(z),b(A),b(Bs),one) for z in zs])
P=ask("BETA.DIST",[(b(z),b(A+20),b(Bs),one) for z in zs])
D=ask("BETA.DIST",[(b(z),b(A),b(Bs),zero) for z in zs])
def cnt(x,y): return sum(1 for u,v in zip(x,y) if u==v)
print("T exact",cnt(T,pred["T"]),"P exact",cnt(P,pred["P"]),"D exact",cnt(D,pred["D"]),"of",len(zs))
json.dump({"zs":[b(z) for z in zs],"T":T,"P":P,"D":D,"ours":ours,"ours2":ours2,"ours3":ours3},open(W+"e1.json","w"))
