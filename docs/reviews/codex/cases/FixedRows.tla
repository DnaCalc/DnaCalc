--------------------------- MODULE FixedRows ---------------------------
(* Two copies of one count, entered normally or with Ctrl+Shift+Enter.
   Does a single Paste preserve the pair on every filtered-out row? *)
EXTENDS Naturals, Sequences
CONSTANT KeepArrayEdits
VARIABLES mask, old, kind, method, turn, left, right
vars == <<mask,old,kind,method,turn,left,right>>
Rows == 1..3
Shown == {r \in Rows: mask \div (2^(r-1)) % 2 = 1}
Fixed(c) == kind=c \/ kind="both" \/ kind="wide"
(* Row 2, the source, always shows. Fill Down ends at the last visible destination. *)
Extent == CASE method="paste" -> Rows [] method="separate" -> Shown
            [] method="fill" -> {r \in Rows: \E i \in Shown: i>=r}
Target(c) == IF KeepArrayEdits /\ Fixed(c) THEN Extent ELSE Shown
Before == CASE old=0 -> <<13,29,17>> [] old=1 -> <<11,11,11>> [] old=2 -> <<29,11,65>>
Counts(hit) == [r \in Rows |-> IF r \in hit THEN (IF turn=6 THEN 47 ELSE 11) ELSE Before[r]]
Sum(v) == v[1]+v[2]+v[3]
Init == /\ mask \in 1..7 /\ old \in 0..2
        /\ kind \in {"normal","left","right","both","wide"}
        /\ method \in {"paste","fill","separate"}
        /\ turn=0 /\ left={} /\ right={}
(* Copy or Fill Down, undo that command group, redo, reopen, clear filter, edit D2. *)
Step(c,hit) == CASE turn=0 \/ turn=2 -> Target(c) [] turn=1 -> {} [] OTHER -> hit
Next == /\ turn<6 /\ turn'=turn+1 /\ UNCHANGED <<mask,old,kind,method>>
        /\ left'=Step("left",left) /\ right'=Step("right",right)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Undo == turn=2 => left={} /\ right={}
Visible == turn>=3 => Shown \subseteq (left \cap right)
Hidden == turn>=3 => left \cup right = Shown
Late == turn=6 /\ mask=5 /\ old=1 /\ method="paste" => Counts(left)=Counts(right)
Balanced == turn=6 /\ Sum(Counts(left))=Sum(Counts(right)) => Counts(left)=Counts(right)
Done == <>(turn=6)
========================================================================
