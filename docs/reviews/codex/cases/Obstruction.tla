------------------------- MODULE Obstruction -------------------------
(* A three-cell sequence starts at 11. The last cell would show 13.
   A formula in that cell also gives 13, but reads a different input.
   Toggle between the two owners twice. Change each input, change a
   reader and save a copy, in any order. *)
EXTENDS Naturals, Sequences, FiniteSets
CONSTANT Sticky
VARIABLES start, path, pending, result, owner
vars == <<start,path,pending,result,owner>>
Count(p,a) == Cardinality({i \in DOMAIN p : p[i]=a})
Blocked(p) == start # (Count(p,"T")=1)
Base(p) == 11+18*Count(p,"A")
Other(p) == 13+34*Count(p,"B")
Last(p,b) == IF b THEN Other(p) ELSE Base(p)+2
Answers(p,b) == LET n == Last(p,b) t == IF Blocked(p) THEN 999 ELSE 3*Base(p)+3
                 IN <<n,t,n*(1+Count(p,"R"))+t>>
Init == /\ start \in BOOLEAN /\ path = <<>> /\ pending=FALSE
        /\ owner=start /\ result=Answers(path,start)
Edit == /\ \E a \in {"T","A","B","R","S"}:
             /\ Count(path,a)<(IF a="T" THEN 2 ELSE 1)
             /\ path'=Append(path,a) /\ pending'=(pending \/ a#"S")
             /\ owner'=IF a="T" /\ (~Sticky \/ Base(path)+2 # Other(path)) THEN Blocked(path') ELSE owner
        /\ UNCHANGED <<start,result>>
Publish == /\ pending /\ pending'=FALSE /\ UNCHANGED <<start,path,owner>>
           /\ result'=Answers(path,owner)
Next == Edit \/ Publish
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Direct == ~pending => result[1]=Last(path,Blocked(path))
Total == ~pending => result[2]=(IF Blocked(path) THEN 999 ELSE Base(path)+Base(path)+1+Base(path)+2)
Reader == ~pending => result[3]=result[2]+Last(path,Blocked(path))*(IF Count(path,"R")=0 THEN 1 ELSE 2)
Done == <>(Len(path)=6 /\ ~pending /\ Blocked(path)=start)
======================================================================
