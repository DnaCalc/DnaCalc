---------------------------- MODULE SplitGuard ----------------------------
(* Split a site and a count into B and C. Column C contains observations
   entered separately or supplied by one formula in C1. The destination
   starts below the anchor. 0 denotes no count. We read C2:C5 separately
   from C1 so an error in the anchor cannot itself change the sum. *)
EXTENDS Naturals
CONSTANT CheckShown
VARIABLES height, row, incoming, spill, replace, skip, step, wrote
settings == <<height,row,incoming,spill,replace,skip>>
vars == <<settings,step,wrote>>
Count(i) == 11+18*(i-1)
Original(i) == IF i<=height THEN Count(i) ELSE 0
Occupied == row<=height
(* Excel set 37: Replace can overwrite a separate formula, never part of a spill. *)
Allow == skip \/ ~Occupied \/ (IF spill THEN ~CheckShown ELSE replace)
Blocked == wrote /\ spill /\ Occupied
Value(i) == IF wrote /\ i=row THEN incoming ELSE IF Blocked THEN 0 ELSE Original(i)
Total(v) == v[2]+v[3]+v[4]+v[5]
Before == [i \in 2..5 |-> Original(i)]
Now == [i \in 2..5 |-> Value(i)]
Init == /\ height \in 2..4 /\ row \in 2..5 /\ incoming \in {11,29,47,65,76,141}
        /\ spill \in BOOLEAN /\ replace \in BOOLEAN /\ skip \in BOOLEAN
        /\ step=0 /\ wrote=FALSE
(* Finish, Undo, Redo, reopen. If the command was refused, check the
   unchanged sheet instead of undoing an unrelated earlier operation. *)
Next == /\ step<4 /\ step'=step+1 /\ UNCHANGED settings
        /\ wrote'=CASE step=1 -> FALSE [] step=3 -> wrote [] OTHER -> Allow /\ ~skip
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Done == <>(step=4)
Restore == step=2 => Now=Before /\ ~Blocked
Skipped == skip => Now=Before /\ ~Blocked
Stop == (~replace \/ spill) /\ Occupied => ~wrote
SameNumber == step=4 /\ ~replace /\ incoming=Original(row) => Total(Now)=Total(Before)
SameSum == step=4 /\ ~replace /\ Total(Now)=Total(Before) => Now=Before
===========================================================================
