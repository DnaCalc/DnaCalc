----------------------------- MODULE SkipLine -----------------------------
(* D2 always has a number. Its optional sparkline reads A2:C2. E2 has
   a number or is blank. E5 initially has a line. A skipped or unselected
   E5 must keep its line without changing what happens to D5. Zero denotes
   no sparkline. Both series end in 47 until the user changes one to 11. *)
EXTENDS Naturals
CONSTANT PerCell
VARIABLES wide, empty, skip, source, old, change, step, lines, counts
params == <<wide,empty,skip,source,old,change>>
vars == <<params,step,lines,counts>>
KeepE == ~wide \/ (skip /\ empty)
Before == <<old,6>>
Wanted == <<IF source THEN 5 ELSE 0, IF KeepE THEN 6 ELSE 0>>
After == IF ~PerCell /\ wide /\ skip /\ empty THEN Before ELSE Wanted
Filled == <<47,IF KeepE THEN 31 ELSE IF empty THEN 0 ELSE 53>>
Init == /\ wide \in BOOLEAN /\ empty \in BOOLEAN /\ skip \in BOOLEAN
        /\ source \in BOOLEAN /\ old \in {0,5,6} /\ change \in {5,6}
        /\ step = 0 /\ lines = Before /\ counts = <<17,31>>
(* Paste, Undo, Redo, reopen, change C5 or C6. *)
Next == /\ step < 5 /\ step' = step+1 /\ UNCHANGED params
        /\ lines' = CASE step \in {0,2} -> After [] step = 1 -> Before [] OTHER -> lines
        /\ counts' = CASE step \in {0,2} -> Filled [] step = 1 -> <<17,31>> [] OTHER -> counts
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Done == <>(step = 5)
Point(row) == IF row = 0 THEN 0 ELSE IF step = 5 /\ change = row THEN 11 ELSE 47
Numbers == counts = (IF step \in {0,2} THEN <<17,31>> ELSE Filled)
Neighbour == lines[2] = (IF step \in {0,2} THEN 6 ELSE Wanted[2])
Binding == lines[1] = (IF step \in {0,2} THEN old ELSE Wanted[1])
Trend == (source /\ old # 0 /\ step \notin {0,2}) => Point(lines[1]) = Point(5)
=============================================================================
