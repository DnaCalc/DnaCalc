--------------------------- MODULE SameCount ---------------------------
(* Six sites initially show 29. L changes a constant into a formula, R
   the reverse, T replaces a sum by another of equal length. I inserts
   a line before the sites. S shortens the spill, then restores it.
   Forget deliberately reuses facts whenever the numbers still agree. *)
EXTENDS Naturals, Sequences, FiniteSets
CONSTANT Forget
VARIABLES path, pending, facts, first
vars == <<path,pending,facts,first>>
N(p,a) == Cardinality({i \in DOMAIN p : p[i]=a})
Tags(p) == <<N(p,"L"),1-N(p,"R"),2+N(p,"T"),4,0,0>>
Read(p,t) == [i \in 1..6 |-> IF i>4 /\ N(p,"S")=1 THEN 10
     ELSE IF t[i]=0 THEN 29 ELSE 129+t[i]]
Init == /\ path = <<>> /\ pending=FALSE /\ first=10
        /\ facts=Read(path,Tags(path))
Edit == /\ \E a \in {"I","L","R","S","T"} :
             /\ N(path,a)<(IF a="S" THEN 2 ELSE 1)
             /\ path'=Append(path,a)
        /\ pending'=TRUE /\ UNCHANGED <<first,facts>>
Publish == /\ pending /\ pending'=FALSE /\ UNCHANGED path
           /\ first'=10+N(path,"I")
           /\ facts'=Read(path,IF Forget THEN Tags(<<>>) ELSE Tags(path))
Next == Edit \/ Publish
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Done == <>(Len(path)=6 /\ ~pending)
Location == ~pending => (first=11)=("I" \in {path[j]:j \in DOMAIN path})
Formulas == ~pending => /\ facts[1]=(IF N(path,"L")=0 THEN 29 ELSE 130)
                       /\ facts[2]=(IF N(path,"R")=0 THEN 130 ELSE 29)
                       /\ facts[3]=(IF N(path,"T")=0 THEN 131 ELSE 132)
Spill == ~pending => /\ facts[4]=133
                     /\ \A i \in 5..6 : facts[i]=(IF N(path,"S")=1 THEN 10 ELSE 29)
=======================================================================
