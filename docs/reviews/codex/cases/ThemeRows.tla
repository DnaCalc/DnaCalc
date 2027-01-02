--------------------------- MODULE ThemeRows ---------------------------
(* One absolute reference pasted into three rows. A filter shows at least
   one row. Ordinary Paste and Classic's plain All skip filtered rows.
   Test whether using the source theme also changes which rows get data. *)
EXTENDS Naturals, Sequences
CONSTANT OrdinaryTheme
VARIABLES mask, data, part, turn, copied
vars == <<mask,data,part,turn,copied>>
Rows == 1..3
Visible == {i \in Rows : (mask \div (2^(i-1))) % 2 = 1}
Special == {"source-theme", "no-borders", "merge-formats", "formulas",
            "formula-formats", "values", "value-formats"}
Wanted == IF part \in Special THEN Rows ELSE Visible
Actual == IF OrdinaryTheme /\ part="source-theme" THEN Visible ELSE Wanted
Input == IF turn=6 THEN 47 ELSE 11
Old == CASE data=0 -> <<13,29,17>> [] data=1 -> <<11,11,11>> [] data=2 -> <<0,11,2*Input>>
PasteValue == IF part \in {"values","value-formats"} THEN 11 ELSE Input
Result(w) == [i \in Rows |-> IF i \in w THEN PasteValue ELSE Old[i]]
Sum(v) == v[1]+v[2]+v[3]
Init == /\ mask \in 1..7 /\ data \in 0..2 /\ part \in Special \cup {"ordinary","all"}
        /\ turn=0 /\ copied={}
(* Paste, Undo, Redo, reopen, remove filter, edit D2. *)
Next == /\ turn<6 /\ turn'=turn+1 /\ UNCHANGED <<mask,data,part>>
        /\ copied'=CASE turn=0 \/ turn=2 -> Actual [] turn=1 -> {} [] OTHER -> copied
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Undo == turn=2 => Result(copied)=Old
Shown == turn \in {1,3,4} => \A i \in Visible : Result(copied)[i]=PasteValue
Targets == turn>=3 => copied=Wanted
Late == turn=6 /\ data=1 /\ mask=5 => Sum(Result(copied))=Sum(Result(Wanted))
Balanced == turn=6 /\ Sum(Result(copied))=Sum(Result(Wanted)) => Result(copied)=Result(Wanted)
Done == <>(turn=6)
=======================================================================
