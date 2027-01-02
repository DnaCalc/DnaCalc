------------------------------ MODULE NameBox ------------------------------
(* Sheet1 has one local name for A2 and no workbook name. The two spellings
   mean the same thing in a formula. The address parser either distinguishes
   them or uses that same key. The name box can define the missing spelling
   for the selected cell. Go To cannot. Each command finishes before the next. *)
EXTENDS Naturals, Sequences
CONSTANT SameKey
VARIABLES history, selected, global
vars == <<history, selected, global>>

Init == /\ history = <<>> /\ selected = 1 /\ global = 0

(* L: type the stored name. B: type its other spelling. G: use Go To with
   that other spelling. S: select A3. Numbers are row numbers in column A.
   A zero global means no definition. A zero destination means no match. *)
Step(action) ==
    LET dest == IF action = "S" THEN 3
                ELSE IF action = "L" \/ SameKey THEN 2 ELSE global
    IN /\ Len(history) < 4
       /\ selected' = IF dest = 0 THEN selected ELSE dest
       /\ global' = IF dest = 0 /\ action = "B" THEN selected ELSE global
       /\ history' = Append(history, action)

Next == \E action \in {"L", "B", "G", "S"}: Step(action)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
NoEdit == global = 0
Ends == <>(Len(history) = 4)
=============================================================================
