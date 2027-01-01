------------------------------ MODULE Preview -------------------------------
(* A1 has a #NAME? error. Replace the n zero arguments of COUNT with
   A1-1 through A1-n. After each box either continue immediately or let
   every current preview arrive. Then accept, replace A1 with 29 and read
   the count. No assumptions about partially delivered groups of replies. *)
EXTENDS Naturals, FiniteSets, Sequences
CONSTANT ProtectExpressions
VARIABLES n, pauses, quoted, result
vars == <<n, pauses, quoted, result>>
Init == /\ n \in 1..5 /\ pauses = <<>> /\ quoted = {} /\ result = <<>>

Fill(wait) ==
    LET i == Len(pauses) + 1 IN
    /\ i <= n
    /\ pauses' = Append(pauses, wait)
    /\ quoted' = IF wait /\ ~ProtectExpressions THEN 1..i ELSE quoted
    /\ UNCHANGED <<n, result>>

Accept == /\ Len(pauses) = n /\ result = <<>>
          /\ result' = <<Cardinality((1..n) \ quoted)>>
          /\ UNCHANGED <<n, pauses, quoted>>
Next == Fill(FALSE) \/ Fill(TRUE) \/ Accept
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Independent == result = <<>> \/ result = <<n>>
Ends == <>(result # <<>>)
=============================================================================
