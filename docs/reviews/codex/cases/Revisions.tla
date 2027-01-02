---------------------------- MODULE Revisions ----------------------------
(* An ordinary, deterministic worksheet. Two counts start equal. Changing
   which one is read may only become visible on a later edit. Model the
   right to publish, not the implementation's queue or its timing. A result
   started before an edit may still arrive after it. 0 means unavailable. *)
EXTENDS Naturals, Sequences
CONSTANT Depth, Fault
VARIABLES book, back, forward, history, epoch, phase, flight, current, save
vars == <<book, back, forward, history, epoch, phase, flight, current, save>>
Pick(b) == b[b[3]]
Init == /\ book = <<11, 11, 1>> /\ back = <<>> /\ forward = <<>>
        /\ history = <<>> /\ epoch = 0 /\ phase = "idle"
        /\ flight = <<>> /\ current = Pick(book) /\ save = <<>>

(* Edits, Undo and Redo create new generations, even on a return to the
   same inputs. A new edit after Undo abandons the old redo branch. *)
Edits == {"L", "R", "S"}
Edit(a) == CASE a = "L" -> [book EXCEPT ![1] = 40 - @]
             [] a = "R" -> [book EXCEPT ![2] = 58 - @]
             [] a = "S" -> [book EXCEPT ![3] = 3 - @]
Move(a) ==
    /\ CASE a \in Edits -> /\ book' = Edit(a)
                           /\ back' = <<book>> \o back /\ forward' = <<>>
         [] a = "U" -> /\ back # <<>> /\ book' = Head(back) /\ back' = Tail(back)
                       /\ forward' = <<book>> \o forward
         [] a = "D" -> /\ forward # <<>> /\ book' = Head(forward) /\ forward' = Tail(forward)
                       /\ back' = <<book>> \o back
    /\ epoch' = epoch + 1 /\ phase' = "running" /\ current' = 0
    /\ UNCHANGED <<flight, save>>

(* C cancels if busy, F requests calculation, W saves a copy. A save
   captures a value or omits it; it does not authorize a late result. *)
Control(a) ==
    /\ UNCHANGED <<book, back, forward, flight, current>>
    /\ CASE a = "C" -> /\ phase = "running" /\ phase' = "paused"
                       /\ epoch' = epoch + 1 /\ UNCHANGED save
         [] a = "F" -> /\ phase' = "running" /\ epoch' = epoch + 1 /\ UNCHANGED save
         [] a = "W" -> /\ save' = <<Pick(book), IF Fault = "cache" /\ flight # <<>>
                                                 THEN flight[2] ELSE current>>
                       /\ UNCHANGED <<phase, epoch>>

(* One abstract turn captures or retires a result. A stale return must
   leave work outstanding. Ordinary commands may arrive between turns. *)
Work ==
    /\ phase = "running" /\ UNCHANGED <<book, back, forward, epoch, save>>
    /\ IF flight = <<>>
       THEN /\ flight' = <<epoch, Pick(book)>> /\ UNCHANGED <<phase, current>>
       ELSE /\ flight' = <<>>
            /\ IF flight[1] = epoch \/ Fault = "late"
               THEN /\ current' = flight[2] /\ phase' = "idle"
               ELSE /\ phase' = IF Fault = "lost" THEN "idle" ELSE "running"
                    /\ UNCHANGED current

Command ==
    /\ Len(history) < Depth
    /\ \E a \in (IF history = <<>> THEN Edits ELSE Edits \cup {"U","D","T","C","F","W"}):
        /\ history' = Append(history, a)
        /\ CASE a \in Edits \cup {"U","D"} -> Move(a)
             [] a = "T" -> Work
             [] OTHER -> Control(a)

(* The driver explicitly requests F9 if the last run was cancelled.
   Cancellation alone makes no promise of automatic resumption. *)
Restart == /\ Len(history) = Depth /\ phase = "paused" /\ Fault # "stuck"
           /\ Control("F") /\ UNCHANGED history
Next == Command \/ (Work /\ UNCHANGED history) \/ Restart
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Fresh == current = 0 \/ current = Pick(book)
Snapshot == save = <<>> \/ save[2] \in {0, save[1]}
Complete == phase = "idle" => current = Pick(book)
Finishes == <>(Len(history) = Depth /\ phase = "idle")
=============================================================================
