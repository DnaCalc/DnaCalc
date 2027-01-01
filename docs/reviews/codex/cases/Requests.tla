------------------------------ MODULE Requests ------------------------------
(* The active workbook. Distinct Calculate Now requests, no edits or cancels.
   Each request also gives the host one step. If a calculation is active,
   the step advances that one. A driver may give more steps between requests.
   cost includes the first step. The other workbook runs to the end on each
   request, so its count is sent. Keep actions for replay on real worksheets. *)
EXTENDS Naturals, Sequences
CONSTANT CountAll, Limit
VARIABLES cost, sent, waiting, left, done, actions
vars == <<cost, sent, waiting, left, done, actions>>

Init == /\ cost \in 1..4 /\ sent = 0 /\ waiting = 0 /\ left = 0
        /\ done = 0 /\ actions = <<>>

Step(request) ==
    LET queue == IF request THEN (IF CountAll THEN waiting+1 ELSE 1) ELSE waiting
        work == IF left = 0 THEN cost ELSE left
    IN /\ IF request THEN sent < Limit ELSE left > 0 \/ waiting > 0
       /\ sent' = IF request THEN sent + 1 ELSE sent
       /\ waiting' = IF left = 0 THEN queue - 1 ELSE queue
       /\ left' = work - 1
       /\ done' = IF work = 1 THEN done + 1 ELSE done
       /\ actions' = Append(actions, IF request THEN "F" ELSE "a")
       /\ UNCHANGED cost

Next == Step(TRUE) \/ Step(FALSE)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Idle == left = 0 /\ waiting = 0
Accounted == Idle => done = sent
Ends == <>(sent = Limit /\ Idle)
=============================================================================
