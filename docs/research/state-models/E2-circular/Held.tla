--------------------------------- MODULE Held ---------------------------------
(* A circular reference with iterative calculation off: what each formula shows  *)
(* over a series of edits and recalculations.  crates/calc-engine/src/recalc.rs  *)
(* module doc 36-50, `keep` (4850-4894: 0 for a formula entered since its last   *)
(* result, else the value it was calculated to, else the file's value, else an   *)
(* empty text), `resume_cycle` (5134-5139), a reader of a kept formula           *)
(* (`Attempt::Kept`, 6368-6370, 2341), the roots of a recalculation              *)
(* (1511-1519: `cycle_members`), `finish` (3190-3197), contract.rs `satisfy`     *)
(* (994-999).  A1 and B1 each hold a constant or read the other; R1 reads A1.    *)
EXTENDS Naturals

CONSTANTS
  MaxEdits,
  FileA, FileB,   \* values the file stored for A1 and B1 (0: none)
  KeepSeesEntry,  \* TRUE: the code, a kept formula entered since its last result shows 0
  KeepReaders     \* TRUE: the code, a formula that reads a kept one is kept too

Cells == {"A", "B", "R"}
Empty == 999          \* the empty text a never-calculated formula with no stored value holds
VARIABLES
  reads,      \* cell -> TRUE: its formula reads the other cell (A1 reads B1, B1 reads A1)
  const,      \* cell -> the constant its formula gives when it reads nothing
  shown,      \* cell -> [v, how]: how is "file" | "none" | "calc" | "held"
  entered,    \* state.entered: formulas entered since their last result
  pending,    \* formulas an edit made dirty
  members,    \* state.cycle_members
  edits,
  before,     \* ghost: what each cell showed, and whether it was entered, before the last recalculation
  justCalc    \* ghost: a recalculation has just published

vars == <<reads, const, shown, entered, pending, members, edits, before, justCalc>>

Cycle == reads["A"] /\ reads["B"]
\* what the formulas give when there is no cycle
TrueA == IF reads["A"] THEN const["B"] ELSE const["A"]
TrueB == IF reads["B"] THEN const["A"] ELSE const["B"]
Truth(c) == IF c = "A" THEN TrueA ELSE IF c = "B" THEN TrueB ELSE TrueA

Init ==
  /\ reads \in [{"A", "B"} -> BOOLEAN] /\ const = [c \in {"A", "B"} |-> 1]
  /\ shown = [c \in Cells |-> IF c = "A" /\ FileA # 0 THEN [v |-> FileA, how |-> "file"]
                              ELSE IF c = "B" /\ FileB # 0 THEN [v |-> FileB, how |-> "file"]
                              ELSE [v |-> 0, how |-> "none"]]
  /\ entered = {} /\ pending = Cells /\ members = {} /\ edits = 0
  /\ before = [c \in Cells |-> [v |-> 0, how |-> "none", entered |-> FALSE]] /\ justCalc = FALSE

\* a formula is entered in A1 or B1: a new constant, or a reference to the other cell
Enter(c, r) ==
  /\ edits < MaxEdits /\ edits' = edits + 1 /\ c \in {"A", "B"}
  /\ reads' = [reads EXCEPT ![c] = r]
  /\ const' = [const EXCEPT ![c] = IF r THEN @ ELSE edits + 2]
  /\ entered' = entered \cup {c}
  /\ pending' = Cells            \* c, the formula that reads it, and R1 through A1
  /\ justCalc' = FALSE
  /\ UNCHANGED <<shown, members, before>>

\* keep(): the value a formula left uncalculated holds
HeldValue(c) ==
  IF KeepSeesEntry /\ c \in entered THEN 0
  ELSE IF shown[c].how \in {"calc", "held"} THEN shown[c].v
  ELSE IF shown[c].how = "file" THEN shown[c].v
  ELSE Empty

\* one recalculation: the pending formulas and the cycle's members of the last one, with their
\* readers.  On a cycle the evaluations of A1 and B1 wait on each other and both are kept; R1
\* reads a kept formula and is kept.  Otherwise everything is calculated.
Recalc ==
  /\ (pending # {} \/ members # {})
  /\ before' = [c \in Cells |-> [v |-> shown[c].v, how |-> shown[c].how, entered |-> c \in entered]]
  /\ IF Cycle
       THEN /\ shown' = [c \in Cells |->
                 IF c = "R" /\ ~KeepReaders THEN [v |-> HeldValue("A"), how |-> "calc"]
                 ELSE [v |-> HeldValue(c), how |-> "held"]]
            /\ members' = Cells
       ELSE /\ shown' = [c \in Cells |-> [v |-> Truth(c), how |-> "calc"]]
            /\ members' = {}
  /\ entered' = {} /\ pending' = {} /\ justCalc' = TRUE
  /\ UNCHANGED <<reads, const, edits>>

Next == Recalc \/ \E c \in {"A", "B"}, r \in BOOLEAN : Enter(c, r)
Spec == Init /\ [][Next]_vars /\ WF_vars(Recalc)

--------------------------------------------------------------------------
\* P1: a formula held by the rule keeps what its cell showed, unless it was entered since.
HeldKeepsWhatItShowed ==
  justCalc => \A c \in Cells :
    (shown[c].how = "held" /\ ~before[c].entered /\ before[c].how \in {"calc", "held", "file"})
      => shown[c].v = before[c].v
\* P2: a formula entered since its last result and left uncalculated shows 0.
EnteredOnACycleShowsZero ==
  justCalc => \A c \in Cells : (shown[c].how = "held" /\ before[c].entered) => shown[c].v = 0
\* P3: a formula that reads a held one is held too, never calculated from the held value.
ReaderOfAHeldIsHeld == justCalc => (shown["A"].how = "held" => shown["R"].how = "held")
\* P4: with no cycle left nothing is held, and every formula shows its value.
NoCycleNothingHeld ==
  (justCalc /\ ~Cycle) => \A c \in Cells : shown[c].how = "calc" /\ shown[c].v = Truth(c)
\* P5: what is held is among the formulas every recalculation calculates again.
HeldAreMembers == justCalc => \A c \in Cells : shown[c].how = "held" => c \in members
\* P6 (liveness): edits are followed by a recalculation.
EditsAreCalculated == []<>(pending = {})
==========================================================================
