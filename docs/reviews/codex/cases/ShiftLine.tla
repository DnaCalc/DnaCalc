-------------------------- MODULE ShiftLine --------------------------
(* A pair of records, then an empty position. Each optional line reads
   its own series outside the cells that move. 0 means no record/line.
   The opened and current sets can differ through Insert or Clear.
   Excel-style $ signs on all coordinates distinguish two saved forms. *)
EXTENDS Naturals
CONSTANT UseCurrent
VARIABLES opened, live, start, insert, change, fixed, step, sites, lines, stopped
params == <<opened,live,start,insert,change,fixed>>
vars == <<params,step,sites,lines,stopped>>
Original == <<1,2,0>>
Charts == [i \in 1..3 |-> IF i \in live THEN i ELSE 0]
InWay(set) == \E i \in set : i >= start
Block == IF UseCurrent THEN InWay(live)
         ELSE InWay(opened) \/ (~fixed /\ opened # {})
Move(v) == [i \in 1..3 |-> CASE i < start -> v[i]
                               [] insert -> IF i = start THEN 0 ELSE v[i-1]
                               [] OTHER -> IF i = 3 THEN 0 ELSE v[i+1]]
Init == /\ opened \in SUBSET (1..2) /\ live \in SUBSET (1..2)
        /\ start \in 1..2 /\ insert \in BOOLEAN /\ change \in 1..2
        /\ fixed \in BOOLEAN
        /\ step = 0 /\ sites = Original /\ lines = Charts /\ stopped = FALSE
(* Shift, restore, repeat, reopen, edit the last point of one series.
   If refused, leave the sheet alone instead of undoing a prior edit. *)
Next == /\ step < 5 /\ step' = step + 1 /\ UNCHANGED <<params,lines>>
        /\ stopped' = (step # 1 /\ Block)
        /\ sites' = IF step = 1 \/ Block THEN Original ELSE Move(Original)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Done == <>(step = 5)
Wanted == IF stopped \/ step \in {0,2} THEN Charts ELSE Move(Charts)
Point(id) == IF id = 0 THEN 0 ELSE IF step = 5 /\ id = change THEN 11 ELSE 47
Together == lines = Wanted
NoGhost == stopped => InWay(live)
Trend == \A i \in 1..3 : (lines[i] # 0 /\ sites[i] # 0 /\ Wanted[i] # 0)
                           => Point(lines[i]) = Point(sites[i])
=======================================================================
