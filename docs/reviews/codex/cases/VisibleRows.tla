--------------------------- MODULE VisibleRows ---------------------------
(* L and R toggle two filters with opposite selections. The one applied
   last controls the shared rows. H folds or unfolds the group. W saves
   and reopens. Keep the whole path so TLC explores distinct edit orders. *)
EXTENDS Naturals, Sequences
CONSTANT KeepOld
VARIABLES offset, path, enabled, filtered, hidden
vars == <<offset, path, enabled, filtered, hidden>>
Span(i) == IF i = 1 THEN 2..5 ELSE (2+offset)..(5+offset)
Reject(i) == {r \in Span(i) : (r+i) % 2 = 1}
Group(on) == IF on[3] THEN {3,4} ELSE {}

Init == /\ offset \in 0..4 /\ path = <<>>
        /\ enabled = <<FALSE, FALSE, FALSE>> /\ filtered = {} /\ hidden = {}

Toggle(i) ==
    /\ enabled' = [enabled EXCEPT ![i] = ~@]
    /\ path' = Append(path, <<"L", "R", "H">>[i])
    /\ UNCHANGED offset
    /\ filtered' = IF i = 3 THEN filtered ELSE
          (IF KeepOld /\ enabled'[i] THEN filtered ELSE filtered \ Span(i))
          \cup (IF enabled'[i] THEN Reject(i) ELSE {})
    /\ hidden' = filtered' \cup Group(enabled')

Reopen == /\ path # <<>> /\ "W" \notin {path[j] : j \in DOMAIN path}
          /\ path' = Append(path, "W") /\ UNCHANGED <<offset, enabled, filtered, hidden>>
Next == /\ Len(path) < 5 /\ (Reopen \/ \E i \in 1..3 : Toggle(i))
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
LastWord == Len(path) = 0 \/ \A i \in 1..2 : path[Len(path)] = <<"L","R">>[i] =>
    hidden \cap Span(i) = (Group(enabled) \cap Span(i)) \cup (IF enabled[i] THEN Reject(i) ELSE {})
Done == <>(Len(path) = 5)
=============================================================================
