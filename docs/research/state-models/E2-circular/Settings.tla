------------------------------- MODULE Settings -------------------------------
(* Switching iterative calculation on and off: crates/calc-engine/src/edit.rs    *)
(* 730-741 (`iteration_changed`) and 946-951 (the formulas the last              *)
(* recalculation found on a circular reference become pending), recalc.rs        *)
(* 1511-1519 (they are roots of every recalculation), `finish` 3195-3197         *)
(* (`cycle_members`), calc-host state.rs 687-702 (a recalculation is due only    *)
(* when something is pending).  A1 and B1 read each other; C1 is apart.          *)
EXTENDS Naturals

CONSTANTS
  MaxToggles,
  MarkOnChange   \* TRUE: the code, a changed setting makes the cycle's formulas pending

Cells == {"A", "B", "C"}
OnCycle == {"A", "B"}
VARIABLES
  iteration,  \* the workbook's setting
  how,        \* cell -> "none" | "held" | "iterated" | "calc": how its shown value came about
  pending, members, toggles

vars == <<iteration, how, pending, members, toggles>>
Init == /\ iteration \in BOOLEAN /\ how = [c \in Cells |-> "none"] /\ pending = Cells
        /\ members = {} /\ toggles = 0

\* WorkbookOp::SetIteration with other settings is committed
Toggle ==
  /\ toggles < MaxToggles /\ toggles' = toggles + 1 /\ iteration' = ~iteration
  /\ pending' = pending \cup (IF MarkOnChange THEN members ELSE {})
  /\ UNCHANGED <<how, members>>

\* a recalculation, which the host starts only when a formula is pending: the pending
\* formulas, the last recalculation's cycle members, and their readers
Recalc ==
  /\ pending # {}
  /\ LET roots == pending \cup members
         closure == roots \cup (IF roots \cap OnCycle # {} THEN OnCycle ELSE {}) IN
     /\ how' = [c \in Cells |-> IF c \notin closure THEN how[c]
                                 ELSE IF c \in OnCycle THEN (IF iteration THEN "iterated" ELSE "held")
                                 ELSE "calc"]
     /\ members' = IF closure \cap OnCycle # {} THEN OnCycle ELSE members
  /\ pending' = {}
  /\ UNCHANGED <<iteration, toggles>>

\* an unrelated formula is entered
EnterC == /\ pending' = pending \cup {"C"} /\ "C" \notin pending
          /\ UNCHANGED <<iteration, how, members, toggles>>

Next == Toggle \/ Recalc \/ EnterC
Spec == Init /\ [][Next]_vars /\ WF_vars(Recalc)

--------------------------------------------------------------------------
\* P1: when nothing is pending, the formulas on the cycle show what the current setting
\*     gives: iterated values with iteration on, held values with it off.
SettingIsApplied ==
  pending = {} => \A c \in OnCycle : how[c] = (IF iteration THEN "iterated" ELSE "held")
\* P2 (liveness): a change of the setting is followed by a recalculation that applies it.
\* (First written as []<>(pending = {}), which only repeats the fairness assumption: it held
\* with MarkOnChange FALSE, where no recalculation follows the change.)
ChangeIsApplied == []<>(\A c \in OnCycle : how[c] = (IF iteration THEN "iterated" ELSE "held"))
==========================================================================
