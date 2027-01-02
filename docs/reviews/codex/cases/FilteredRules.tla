--------------------------- MODULE FilteredRules ---------------------------
(* Copy a single count to a range under a filter. Each nonzero limit
   allows and highlights counts at most that large. Zero means no rule.
   Compare one paste with pasting separately to the rows in view. *)
EXTENDS Naturals, Sequences
CONSTANT KeepRules
VARIABLES visible, old, source, path, counts, limits, attempt, accepted
vars == <<visible, old, source, path, counts, limits, attempt, accepted>>
Rows == 1..3
Original == <<13,29,17>>
Allowed(n,x) == x = 0 \/ n <= x
Lit(n,x) == x # 0 /\ n <= x
Init == /\ visible \in (SUBSET Rows) \ {{}}
        /\ old \in {0,30,50} /\ source \in {0,20,30,50}
        /\ path = <<>> /\ counts = Original
        /\ limits = [r \in Rows |-> old]
        /\ attempt = 0 /\ accepted = FALSE
Expected == [r \in Rows |-> IF r \in visible THEN source ELSE old]
Copied == [r \in Rows |-> IF r \in visible THEN 11 ELSE Original[r]]
PastedRules(a) == IF KeepRules \/ a = "separate" THEN Expected ELSE [r \in Rows |-> source]
Paste(a) == /\ path = <<>> /\ path' = <<a>>
            /\ counts' = Copied
            /\ limits' = PastedRules(a)
            /\ UNCHANGED <<visible, old, source, attempt, accepted>>
Edit == LET n == Len(path)
        IN /\ n \in 1..4
           /\ path' = Append(path, <<"undo","redo","reopen","show">>[n])
           /\ counts' = IF n = 1 THEN Original ELSE Copied
           /\ limits' = IF n = 1 THEN [r \in Rows |-> old]
                        ELSE IF n = 2 THEN PastedRules(path[1]) ELSE limits
           /\ UNCHANGED <<visible, old, source, attempt, accepted>>
Enter == /\ Len(path) = 5 /\ path' = Append(path,"type")
         /\ attempt' \in {23,47,53} /\ accepted' = Allowed(attempt',limits[2])
         /\ counts' = IF accepted' THEN [counts EXCEPT ![2] = attempt'] ELSE counts
         /\ UNCHANGED <<visible, old, source, limits>>
Next == Paste("batch") \/ Paste("separate") \/ Edit \/ Enter
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Preserved == \A r \in Rows \ visible : limits[r] = old
LooksRight == \A r \in Rows : Lit(Copied[r],Expected[r]) = Lit(Copied[r],limits[r])
                            /\ Allowed(Copied[r],Expected[r]) = Allowed(Copied[r],limits[r])
NoSurprise == Len(path) # 6 \/ ~LooksRight \/ accepted = Allowed(attempt,Expected[2])
NoLoss == Len(path) # 6 \/ ~accepted \/ Allowed(attempt,Expected[2])
Done == <>(Len(path) = 6)
=============================================================================
