------------------------- MODULE ShownField -------------------------
(* A is Count, B starts as Finch. D reads the current row of Finch.
   E passes D's displayed reference to INDIRECT. N renames Finch to
   Count followed by a space, R restores Finch. U commits the displayed
   formula, B changes the second count, P saves and reopens. A protected
   label keeps its brackets. A bare trailing space disappears on input. *)
EXTENDS Naturals, Sequences
CONSTANT Preserve
VARIABLES path, initial, bare, field
vars == <<path,initial,bare,field>>
Used(p) == {p[i] : i \in DOMAIN p}
Padded(p) == "N" \in Used(p) /\ "R" \notin Used(p)
Parse(p,f) == IF f=2 /\ Padded(p) /\ bare /\ ~Preserve THEN 1 ELSE f
Counts == <<11,IF "B" \in Used(path) THEN 47 ELSE initial>>
direct == Counts[field]
audit == Counts[Parse(path,field)]
Init == /\ path = <<>> /\ initial \in {11,29} /\ bare \in BOOLEAN /\ field=2
Next == /\ \E a \in {"N","R","U","B","P"} \ Used(path) :
             /\ a="R" => Padded(path)
             /\ path'=Append(path,a)
             /\ field'=IF a="U" THEN Parse(path,field) ELSE field
        /\ UNCHANGED <<initial,bare>>
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Done == <>(Len(path)=5)
Audit == direct=audit
Keeps == direct=Counts[2]
AfterRestore == "R" \in Used(path) => Keeps
Silent == (initial=11 /\ Len(path)=5 /\ path[5]="B" /\ path[4]="P") => Keeps
======================================================================
