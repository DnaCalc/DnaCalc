---------------------------- MODULE AddVisit ----------------------------
(* Use a card to add a visit to a second list. The identifier in the
   list must select the same card. The model numbers types, not rows:
   1 is text "007", 2 the number 7 and 3 ordinary text "Owl".
   An edit to another visit should not affect this attribution. *)
EXTENDS Naturals, Sequences
CONSTANT ParseDisplay
VARIABLES formula, cards, request, step, actual, counts
vars == <<formula, cards, request, step, actual, counts>>
Write(k) == IF ParseDisplay /\ k = 1 /\ k \in formula THEN 2 ELSE k
Init == /\ cards \in {{1,2,3},{1,3},{2,3}} /\ formula \in SUBSET cards
        /\ request \in [1..2 -> cards] /\ step=0 /\ actual = <<>> /\ counts = <<>>
(* Add, type a count, Undo that count, Redo it, save and reopen. Repeat.
   Use the same first count twice before changing just the second. *)
Next == LET i == IF step < 5 THEN 1 ELSE 2 IN
        /\ step < 11 /\ step' = step+1
        /\ actual' = IF step \in {0,5} THEN Append(actual,Write(request[i])) ELSE actual
        /\ counts' = CASE step \in {0,5} -> Append(counts,0)
                       [] step \in {1,3,6,8} -> [counts EXCEPT ![i]=11]
                       [] step \in {2,7} -> [counts EXCEPT ![i]=0]
                       [] step=10 -> [counts EXCEPT ![2]=47]
                       [] OTHER -> counts
        /\ UNCHANGED <<cards,formula,request>>
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Value(key,items,i) == IF i \in DOMAIN counts /\ items[i]=key THEN counts[i] ELSE 0
Sum(key,items) == Value(key,items,1) + Value(key,items,2)
Belongs == \A i \in DOMAIN actual : actual[i]=request[i]
Listed == \A i \in DOMAIN actual : actual[i] \in cards
(* The visit count and total birds can remain right for the list as a whole. *)
RightCard == step # 10 \/ ~Listed \/ \A k \in cards : Sum(k,actual)=Sum(k,request)
Done == <>(step=11)
=========================================================================
