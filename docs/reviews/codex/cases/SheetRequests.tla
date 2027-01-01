--------------------------- MODULE SheetRequests ---------------------------
(* Manual, two independent sheets. First and last request: Calculate Sheet
   on the clean sheet (S). Middle request: Calculate Now (F). Only F can
   refresh the other sheet's one dirty formula. Each accepted request gives
   the host one step. Allow extra steps (a) whenever there is work. *)
EXTENDS Naturals, Sequences
CONSTANT KeepWaiting
VARIABLES cost, sent, left, waiting, actions, runs
vars == <<cost, sent, left, waiting, actions, runs>>

Init == /\ cost \in 1..4 /\ sent = 0 /\ left = 0 /\ waiting = FALSE
        /\ actions = <<>> /\ runs = <<>>

(* A sheet request is refused while a run is active. With no run active it
   takes the request flag for itself, even if a workbook run was waiting.
   The comparison model keeps that workbook run for the next idle slot. *)
Sheet == /\ sent \in {0, 2}
         /\ sent' = sent + 1
         /\ actions' = Append(actions, "S")
         /\ IF left > 0 THEN UNCHANGED <<left, waiting, runs>>
                        ELSE /\ left' = cost - 1
                             /\ waiting' = (KeepWaiting /\ waiting)
                             /\ runs' = Append(runs, "S")
         /\ UNCHANGED cost

(* Starting F finishes it in one step. Otherwise its step goes to S. *)
Step(request) ==
    /\ IF request THEN sent = 1 ELSE left > 0 \/ waiting
    /\ actions' = Append(actions, IF request THEN "F" ELSE "a")
    /\ sent' = IF request THEN 2 ELSE sent
    /\ IF left = 0 THEN /\ runs' = Append(runs, "F")
                        /\ waiting' = FALSE
                        /\ UNCHANGED left
                   ELSE /\ left' = left - 1
                        /\ waiting' = (request \/ waiting)
                        /\ UNCHANGED runs
    /\ UNCHANGED cost

Next == Sheet \/ Step(TRUE) \/ Step(FALSE)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Finished == sent = 3 /\ left = 0 /\ ~waiting
Covered == Finished => \E i \in DOMAIN runs : runs[i] = "F"
Ends == <>Finished
=============================================================================
