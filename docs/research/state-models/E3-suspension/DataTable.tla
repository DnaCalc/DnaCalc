------------------------------ MODULE DataTable ------------------------------
(* One what-if data table cell: crates/calc-engine/src/data_table.rs             *)
(* `evaluate_cell` (52-142), `WhatIf::value` and its memo (214-233),             *)
(* `WhatIf::evaluate` (235-297), the substituted reader (329-415).               *)
(* Workbook: input I; G reads I; F reads G and O; O reads nothing of I.  The     *)
(* table cell asks for F with I set to a substituted value.                      *)
EXTENDS Naturals

CONSTANTS
  OPending,     \* O is a formula this recalculation has still to evaluate
  UseMemo,      \* TRUE: the code, an affected formula's value under the substitution is kept
  KeepPrivate,  \* TRUE: the code, nothing of the substitution is staged. FALSE: mutation
  Substitute,   \* TRUE: the code, an affected formula is evaluated under the substituted input
  WaitOnPending \* TRUE: the code, a read of a cell still to be calculated ends the table cell's
                \* evaluation with a wait (data_table.rs:83, 135).  FALSE: the read is tried again

Real == 1       \* the value I really holds
Sub == 2        \* the value the table cell substitutes
VARIABLES
  staged,   \* what the recalculation holds for G and F: the value of I each was computed from
  memo,     \* formula -> 0 (none) | 8 (being evaluated) | the value of I its value was computed from
  evals,    \* ghost: formula -> evaluations under the substitution
  pc,       \* "start" | "F" | "G" | "backF" | "done"
  result    \* 0, or the value of I the table cell's result was computed from; 9 = waits

vars == <<staged, memo, evals, pc, result>>
Init == /\ staged = [n \in {"G", "F"} |-> Real] /\ memo = [n \in {"G", "F"} |-> 0]
        /\ evals = [n \in {"G", "F"} |-> 0] /\ pc = "start" /\ result = 0

\* evaluate_cell: the overrides are read, then the table's formula F is asked for
Start == /\ pc = "start" /\ pc' = "F" /\ memo' = [memo EXCEPT !["F"] = 8]
         /\ evals' = [evals EXCEPT !["F"] = @ + 1] /\ UNCHANGED <<staged, result>>
\* F reads O, a cell the substitution does not reach: as the recalculation stands, or a wait
ReadO == /\ pc = "F"
         /\ IF OPending /\ ~WaitOnPending THEN UNCHANGED <<pc, result>>
            ELSE IF OPending THEN pc' = "done" /\ result' = 9 ELSE pc' = "G" /\ UNCHANGED result
         /\ UNCHANGED <<staged, memo, evals>>
\* F reads G, an affected formula: its value under the substitution (WhatIf::value)
EvalG == /\ pc = "G"
         /\ memo' = [memo EXCEPT !["G"] = IF Substitute THEN Sub ELSE staged["G"]]
         /\ evals' = [evals EXCEPT !["G"] = IF UseMemo /\ memo["G"] # 0 THEN @ ELSE @ + 1]
         /\ staged' = IF KeepPrivate THEN staged ELSE [staged EXCEPT !["G"] = Sub]  \* (with Substitute)
         /\ pc' = "backF" /\ UNCHANGED result
\* F reads G a second time (two references), then completes with G's substituted value
ReadGAgain == /\ pc = "backF"
              /\ evals' = [evals EXCEPT !["G"] = IF UseMemo THEN @ ELSE @ + 1]
              /\ memo' = [memo EXCEPT !["F"] = memo["G"]]
              /\ result' = memo["G"] /\ pc' = "done" /\ UNCHANGED staged
Next == Start \/ ReadO \/ EvalG \/ ReadGAgain
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)

--------------------------------------------------------------------------
\* P1: the substitution never reaches what the recalculation holds for other cells.
NothingLeaks == \A n \in {"G", "F"} : staged[n] = Real
\* P2: each affected formula is evaluated once per table cell.
OncePerTableCell == \A n \in {"G", "F"} : evals[n] <= 1
\* P3: the table cell shows the formula under the substituted input, or waits for a cell the
\*     recalculation has still to calculate.
TableCellIsRight == pc = "done" => (IF OPending THEN result = 9 ELSE result = Sub)
\* P4 (liveness): the table cell's evaluation ends.
Ends == <>(pc = "done")
==========================================================================
