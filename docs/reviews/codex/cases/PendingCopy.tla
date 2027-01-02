---------------------------- MODULE PendingCopy ----------------------------
(* Four formula cells with constant answers. Paste the selected columns
   once or twice across a row in Manual. V copies the pasted cells
   as values elsewhere; C calculates. No input changes. *)
EXTENDS Naturals, FiniteSets, Sequences
CONSTANT UseSelection
VARIABLES counts, cols, path, formulas, shown, saved
vars == <<counts, cols, path, formulas, shown, saved>>
Init == /\ counts \in {<<11,29,47,53>>, <<11,47,47,53>>,
                       <<11,29,11,29>>, <<11,11,11,11>>}
        /\ cols \in (SUBSET (1..4)) \ {{}}
        /\ path = <<>> /\ formulas = <<>> /\ shown = <<>> /\ saved = <<>>

Picked == SelectSeq(<<1,2,3,4>>, LAMBDA i : i \in cols)
Width == Len(Picked)
Span == Picked[Width] - Picked[1] + 1
(* For the control, locate the column by the number of selected columns
   before it. The suspect rule instead walks every physical column. *)
Origin(offset) == IF UseSelection
    THEN CHOOSE c \in cols : Cardinality({i \in cols : i < c}) = offset % Width
    ELSE Picked[1] + (offset % Span)
Paste(n) ==
    /\ path = <<>> /\ path' = <<n>> /\ UNCHANGED <<counts, cols, saved>>
    /\ formulas' = [j \in 1..(n*Width) |-> counts[Picked[1 + ((j-1) % Width)]]]
    /\ shown' = [j \in DOMAIN formulas' |-> counts[Origin(j-1)]]

Step(a) ==
    /\ path # <<>> /\ a \notin {path[i] : i \in 2..Len(path)}
    /\ path' = Append(path,a) /\ UNCHANGED <<counts, cols, formulas>>
    /\ shown' = IF a = "C" THEN formulas ELSE shown
    /\ saved' = IF a = "V" THEN shown ELSE saved
Next == (\E n \in 1..2 : Paste(n)) \/ (\E a \in {"C","V"} : Step(a))
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)

Source == shown = formulas
Repeat == Len(path) = 0 \/ path[1] = 1 \/ SubSeq(shown,1,Width) # SubSeq(formulas,1,Width)
          \/ shown = formulas
Permanent == Len(path) < 3 \/ saved = shown
Done == <>(Len(path) = 3)
=============================================================================
