---------------------------- MODULE FilterLine ----------------------------
(* B2:C5. Fill Right either in one rectangle or on visible rows separately.
   At least one row shows. Each C cell has a count and can have a sparkline.
   0 means absent, 1 the original series, 2 the series copied from B. *)
EXTENDS Naturals
CONSTANT RespectFilter
VARIABLES mask, separate, source, old, change, step, counts, lines
params == <<mask,separate,source,old,change>>
vars == <<params,step,counts,lines>>
Rows == 1..4
Visible == {i \in Rows : (mask \div (2^(i-1))) % 2 = 1}
Between(i) == (\E a \in Visible : a <= i) /\ (\E b \in Visible : i <= b)
Covered(i) == IF separate \/ RespectFilter THEN i \in Visible ELSE Between(i)
Before == [i \in Rows |-> 20+i]
Filled == [i \in Rows |-> IF i \in Visible THEN 10+i ELSE Before[i]]
Original == [i \in Rows |-> old]
Copied == [i \in Rows |-> IF Covered(i) THEN source ELSE old]
Wanted(i) == IF i \in Visible THEN source ELSE old
Init == /\ mask \in 1..15 /\ separate \in BOOLEAN
        /\ source \in {0,2} /\ old \in {0,1} /\ change \in Rows
        /\ step = 0 /\ counts = Before /\ lines = Original
(* Fill, Undo, Redo, reopen, clear the filter, edit one original series, reopen. *)
Next == /\ step < 7 /\ step' = step+1 /\ UNCHANGED params
        /\ counts' = CASE step \in {0,2} -> Filled [] step = 1 -> Before [] OTHER -> counts
        /\ lines' = CASE step \in {0,2} -> Copied [] step = 1 -> Original [] OTHER -> lines
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Done == <>(step = 7)
Numbers == counts = IF step \in {0,2} THEN Before ELSE Filled
Shown == \A i \in Visible : lines[i] = IF step \in {0,2} THEN old ELSE source
Skipped == \A i \in Rows \ Visible : lines[i] = old
Point(s) == IF s = 0 THEN 0 ELSE IF s = 1 /\ step >= 6 THEN 11 ELSE 47
Trend == (source = 2 /\ old = 1 /\ step = 7) => Point(lines[change]) = Point(Wanted(change))
=============================================================================
