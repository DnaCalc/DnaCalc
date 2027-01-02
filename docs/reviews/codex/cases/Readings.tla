----------------------------- MODULE Readings -----------------------------
(* A site has three readings. Move the entire set twice into vacant cells,
   reuse one vacated position for a second site, change a reading, and save.
   All displays of the first set must agree after every completed edit.
   Slots 1, 2, 3 stand for B2:B4, D2:D4, F2:F4. Zero means an empty cell.
   uses holds the slots read by a formula, name, chart and sparkline, in order.
   LeftBehind = 0 moves every reference; 4 fixes the sparkline to slot 1.
   S takes a snapshot. The replay rebuilds it separately. The model makes
   no assumptions about which worker runs a formula or when it finishes. *)
EXTENDS Naturals, Sequences, FiniteSets
CONSTANT LeftBehind
VARIABLES path, route, data, uses
vars == <<path,route,data,uses>>
Empty == <<0,0,0>>
Spots == 1..3
N(p,c) == Cardinality({i \in DOMAIN p:p[i]=c})
Here(p) == route[1+N(p,"M")]
Points(p) == <<11,29+24*N(p,"E"),47>>
Other == <<47,29,11>>
Init == /\ route \in {<<1,2,3>>,<<1,2,1>>,<<1,3,2>>,<<1,3,1>>}
        /\ path = <<>> /\ data = <<Points(path),Empty,Empty>>
        /\ uses = <<1,1,1,1>>
Next == /\ UNCHANGED route
        /\ \E c \in {"M","E","R","S"}:
             /\ N(path,c)<(IF c="M" THEN 2 ELSE 1)
             /\ path'=Append(path,c)
             /\ LET i == Here(path) j == Here(path') IN
                CASE c="M" -> /\ data[j]=Empty /\ data'=[data EXCEPT ![i]=Empty, ![j]=data[i]]
                               /\ uses'=[k \in 1..4 |-> IF k=LeftBehind THEN uses[k] ELSE j]
                  \* Reuse the most recently vacated slot only if it stays vacant.
                  [] c="R" -> /\ N(path,"M")>0 /\ (N(path,"M")=2 \/ route[3]#1)
                               /\ data'=[data EXCEPT ![route[N(path,"M")]]=Other] /\ UNCHANGED uses
                  [] c="E" -> /\ data'=[data EXCEPT ![i][2]=53] /\ UNCHANGED uses
                  [] c="S" -> UNCHANGED <<data,uses>>
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Same == \A k \in 1..4: data[uses[k]]=Points(path)
One == {i \in Spots:data[i]=Points(path)}={Here(path)}
Total(points) == points[1]+points[2]+points[3]
StillRising == LET shown == data[uses[4]] IN
               (N(path,"S")=1 /\ N(path,"R")=1 /\ Total(shown)=Total(Points(path))) => shown[3]>shown[1]
Closed == <>(Len(path)=5)
============================================================================
