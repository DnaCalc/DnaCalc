---------------------------- MODULE Empty ----------------------------
(* rows identifies the table contents, not the number of rows:
   1 original, 0 emptied by D, 2 refilled by R. X changes a separate
   input, F requests calculation, S saves a copy. While held, stored is
   not an answer. A rebuilt copy always reads the authored cells. *)
EXTENDS Naturals, Sequences
CONSTANT Frozen
VARIABLES path, rows, offset, stored, status
vars == <<path,rows,offset,stored,status>>
Used(p) == {p[i]: i \in DOMAIN p}
Now(r,x) == <<r,x>>
Want(p) == <<IF "R" \in Used(p) THEN 2 ELSE IF "D" \in Used(p) THEN 0 ELSE 1,
             IF "X" \in Used(p) THEN 17 ELSE 7>>
Init == /\ path = <<>> /\ rows=1 /\ offset=7 /\ stored=Now(rows,offset) /\ status="current"
Move(a) == /\ path'=Append(path,a)
           /\ a#"R" \/ "D" \in Used(path)
           /\ rows'=CASE a="D" -> 0 [] a="R" -> 2 [] OTHER -> rows
           /\ offset'=IF a="X" THEN 17 ELSE offset
           /\ status'=CASE a="D" -> "held" [] a="S" -> status [] OTHER -> "current"
           /\ stored'=IF a \in {"D","S"} \/ (Frozen /\ status="held" /\ a="R") THEN stored ELSE Now(rows',offset')
Next == \E a \in {"D","R","S","X","F"} \ Used(path) : Move(a)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Authored == Now(rows,offset)=Want(path)
Current == status="current" => stored=Want(path)
Done == <>(Len(path)=5 /\ stored = <<2,17>> /\ status="current")
========================================================================
