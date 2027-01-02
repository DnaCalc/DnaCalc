-------------------------- MODULE Boundary --------------------------
(* C3:D4 belongs to a fixed array. C1 (side 0) or D1 (side 1) spills
   down to row 2 or tries to reach row 4. Toggle twice, change both
   inputs independently and save once, in any order. Finishing a
   calculation publishes results for the latest inputs. *)
EXTENDS Naturals, Sequences, FiniteSets
CONSTANT Blind
VARIABLES start, side, path, pending, cells
vars == <<start,side,path,pending,cells>>
Count(p,a) == Cardinality({i \in DOMAIN p : p[i]=a})
Length(p) == IF Count(p,"T")=1 THEN 6-start ELSE start
Fixed(p) == IF Count(p,"F")=1 THEN 41 ELSE 11
Base(p) == IF Count(p,"D")=1 THEN 23 ELSE 11
(* All counts are positive. Two zeros mean #SPILL! and an empty cell.
   Blind deliberately checks only the fixed anchor when growing. *)
Values(p) == LET d == Base(p) f == Fixed(p) IN
   IF Length(p)=2 THEN <<d,d+1,f,f+1,f+2,f+3>>
   ELSE IF Blind /\ side=1 /\ Count(p,"T")>0 THEN <<d,d+1,f,d+2,f+2,d+3>>
   ELSE <<0,0,f,f+1,f+2,f+3>>
Init == /\ start \in {2,4} /\ side \in {0,1} /\ path = <<>> /\ pending=FALSE /\ cells=Values(path)
Step == /\ \E a \in {"T","D","F","S"}:
             /\ Count(path,a)<(IF a="T" THEN 2 ELSE 1)
             /\ path'=Append(path,a) /\ pending'=(pending \/ a#"S")
        /\ UNCHANGED <<start,side,cells>>
Finish == /\ pending /\ pending'=FALSE /\ cells'=Values(path) /\ UNCHANGED <<start,side,path>>
Next == Step \/ Finish
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Stable == ~pending => \A i \in 3..6: cells[i]=Fixed(path)+i-3
Adjacent == ~pending => IF Length(path)>2 THEN cells[1]=0 /\ cells[2]=0
                        ELSE cells[1]=Base(path) /\ cells[2]=Base(path)+1
Done == <>(Len(path)=5 /\ ~pending /\ Length(path)=start)
======================================================================
