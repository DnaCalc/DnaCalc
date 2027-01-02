--------------------------- MODULE CopyAddress ---------------------------
(* Original G1 is IFERROR(K3,0). The table in A1:A2 has one count, 11.
   Copy the sheet or paste just the table at D1. Only the original K3
   should determine G1. In this small domain K3 is the only candidate
   name which is also a cell address. *)
EXTENDS Naturals, Sequences
CONSTANT AvoidAddress
VARIABLES history, source, start, route, command, copyName, reads
vars == <<history, source, start, route, command, copyName, reads>>

Init == /\ history = <<>> /\ source \in {"K", "K_"} /\ start \in {11, 47}
        /\ route \in {"sheet", "paste"} /\ command \in {"D", "R", "V"}
        /\ (command = "D" => route = "sheet")
        /\ copyName = "" /\ reads = "cell"

Done(a) == \E i \in DOMAIN history : history[i] = a
Candidate == source \o "3"
(* Excel set 33: in this domain K becomes K_3 and K_ becomes K__3. *)
Fresh == IF AvoidAddress THEN source \o "_3" ELSE Candidate
Cell == IF Done("E") THEN 53 ELSE start
CopiedCount == IF Done("M") THEN 29 ELSE 11
Result == CASE reads = "cell" -> Cell
            [] reads = "lost" -> 0
            [] OTHER -> CopiedCount
Actions == {"C", "P", "E", command} \cup (IF command = "D" THEN {} ELSE {"M"})

(* C copies, P saves and reopens, E edits the original K3, M edits the
   copied count. D deletes the new sheet, R renames the copied table,
   V converts it to a range. No formula is entered again. *)
Step(a) ==
    /\ ~Done(a)
    /\ (a \in {command, "M"} => Done("C"))
    /\ history' = Append(history, a)
    /\ UNCHANGED <<source, start, route, command>>
    /\ copyName' = CASE a = "C" -> Fresh
                     [] a = "R" -> "Robins"
                     [] a \in {"D", "V"} -> ""
                     [] OTHER -> copyName
    /\ reads' = IF a = command /\ copyName = "K3"
                THEN [D |-> "lost", R |-> "table", V |-> "range"][a]
                ELSE reads

Next == \E a \in Actions : Step(a)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
FollowsCell == Result = Cell
KeepsReference == reads = "cell"
Ends == <>(\A a \in Actions : Done(a))
==========================================================================
