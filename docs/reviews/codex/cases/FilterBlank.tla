------------------------------ MODULE FilterBlank ------------------------------
(* The filter keeps site 2. With two entries it is on row 3 (29 birds).
   With one it is on row 2 (11 birds) and A3 is empty. No work is pending.
   Reopening records the current height. Editing leaves visibility alone.
   KnownEmpty distinguishes a calculated blank from unavailable input. *)
EXTENDS Naturals, Sequences
CONSTANT KnownEmpty
VARIABLES history, opened, height, subtotal
vars == <<history, opened, height, subtotal>>

Init == /\ history = <<>> /\ opened = 0 /\ height = 2 /\ subtotal = 29
Readable == KnownEmpty \/ height >= opened
Count == IF height = 2 THEN 29 ELSE 11

Step(action) ==
    /\ Len(history) < 5
    /\ history' = Append(history, action)
    /\ opened' = IF action = "Open" THEN height ELSE opened
    /\ height' = IF action = "Edit" THEN 3 - height ELSE height
    /\ subtotal' = IF action = "Reapply" /\ Readable THEN Count ELSE subtotal

Next == \E action \in {"Open", "Edit", "Reapply"}: Step(action)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
FollowsSite == IF Len(history) = 0 THEN TRUE
               ELSE history[Len(history)] = "Reapply" => subtotal = Count
Ends == <>(Len(history) = 5)
=============================================================================
