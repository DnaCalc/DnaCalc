--------------------------- MODULE Crossing ---------------------------
(* A2 spills across, B1 down. S swaps which one supplies B2. H and V
   change the two starting counts independently. N defines a missing
   third name as B2. The first name always reads B2 and the second 29.
   Read all three names in order or in reverse, then repeat the first
   lookup twice. Miss deliberately keeps the old missing-name decision. *)
EXTENDS Naturals, Sequences, FiniteSets
CONSTANT Miss
VARIABLES start, path, pending, answers, remembered
vars == <<start,path,pending,answers,remembered>>
N(p,a) == Cardinality({i \in DOMAIN p : p[i]=a})
Across(p) == (N(p,"S")=1) # start
Site(p) == IF Across(p) THEN 29+18*N(p,"H") ELSE 29+32*N(p,"V")
Defined(p) == N(p,"N")=1
Lookup(p,exists) == LET a == Site(p)
                        b == IF exists THEN a ELSE 29
                    IN IF Across(p) THEN <<a,29,b,a,a>> ELSE <<b,29,a,b,b>>
Init == /\ start \in BOOLEAN /\ path = <<>> /\ pending=FALSE
        /\ remembered=FALSE /\ answers=Lookup(path,FALSE)
Edit == /\ \E a \in {"S","H","V","N"} :
             /\ N(path,a)<(IF a="S" THEN 2 ELSE 1)
             /\ path'=Append(path,a)
        /\ pending'=TRUE /\ UNCHANGED <<start,answers,remembered>>
Publish == /\ pending /\ pending'=FALSE
           /\ remembered'=IF Miss THEN remembered ELSE Defined(path)
           /\ answers'=Lookup(path,remembered') /\ UNCHANGED <<start,path>>
Next == Edit \/ Publish
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Done == <>(Len(path)=5 /\ ~pending)
Readers == ~pending =>
    LET i == IF Across(path) THEN 1 ELSE 3
    IN /\ answers[i] = Site(path)
       /\ answers[4-i] = (IF Defined(path) THEN Site(path) ELSE 29)
FixedMiddle == ~pending => answers[2]=29
Repeats == ~pending => (answers[4]=answers[1] /\ answers[5]=answers[1])
=======================================================================
