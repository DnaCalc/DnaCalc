---------------------------- MODULE FileText ----------------------------
(* B1 refers to workbook name Robins. C1 is FORMULATEXT(B1).
   D1 includes B1 only if C1 names the destination file, Wren.xlsx.
   Each action runs to completion, in Automatic. A = Save As Wren,
   S = Save, R = reopen last save, E = edit the count, F = calculate
   in full. No discarded edits. Both versions write all three results. *)
EXTENDS Naturals, Sequences
CONSTANT NewContext
VARIABLES history, file, live, disk, dirty
vars == <<history, file, live, disk, dirty>>

Reading(book, n) == <<book, n, IF book = "Wren" THEN n ELSE 0>>
Init == /\ history = <<>> /\ file = "Birds" /\ dirty = FALSE
        /\ live = Reading(file, 11) /\ disk = live

Step(a) ==
    /\ ~(\E i \in DOMAIN history : history[i] = a)
    /\ (a = "R" => ~dirty)
    /\ history' = Append(history, a)
    /\ file' = IF a = "A" THEN "Wren" ELSE file
    /\ dirty' = IF a \in {"S", "A"} THEN FALSE ELSE dirty \/ a = "E"
    /\ live' = Reading(file', IF a = "E" THEN 47 ELSE live[2])
    /\ disk' = IF a \in {"A","S"} THEN (IF NewContext THEN live' ELSE live) ELSE disk

Next == \E a \in {"A","S","R","E","F"}: Step(a)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Saved == ~dirty => disk = live
Audit == ~dirty => disk[3] = live[3]
==========================================================================
