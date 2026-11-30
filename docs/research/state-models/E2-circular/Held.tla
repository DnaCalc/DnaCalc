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
  KeepReaders,    \* TRUE: the code, a formula that reads a kept one is kept too
  KeepHolds,      \* TRUE: the code, keep() gives the value the cell held (recalc.rs:4860-4881)
  MembersAreRoots, \* TRUE: the code, the last cycle's formulas are roots of every recalculation (1511-1519)
  RecordMembers,  \* TRUE: the code, finish() records the cycle's formulas (3195-3197)
  EditDirtiesReaders \* TRUE: the code, an edit makes the readers of the edited cell pending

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
  \* c and its readers: the other formula when it reads c, and R1 through A1
  /\ pending' = pending \cup {c} \cup
       (IF ~EditDirtiesReaders THEN {}
        ELSE IF c = "A" THEN {"R"} \cup (IF reads["B"] THEN {"B"} ELSE {})
        ELSE (IF reads["A"] THEN {"A", "R"} ELSE {}))
  /\ justCalc' = FALSE
  /\ UNCHANGED <<shown, members, before>>

\* keep(): the value a formula left uncalculated holds
HeldValue(c) ==
  IF KeepSeesEntry /\ c \in entered THEN 0
  ELSE IF ~KeepHolds THEN 0
  ELSE IF shown[c].how \in {"calc", "held"} THEN shown[c].v
  ELSE IF shown[c].how = "file" THEN shown[c].v
  ELSE Empty

\* one recalculation: the pending formulas and the cycle's members of the last one, with their
\* readers.  On a cycle the evaluations of A1 and B1 wait on each other and both are kept; R1
\* reads a kept formula and is kept.  Otherwise everything is calculated.
Recalc ==
  /\ (pending # {} \/ members # {})
  /\ before' = [c \in Cells |-> [v |-> shown[c].v, how |-> shown[c].how, entered |-> c \in entered]]
  /\ LET roots == pending \cup (IF MembersAreRoots THEN members ELSE {})
         \* the dirty closure: readers of the roots through the references as they are now
         r1 == IF ~EditDirtiesReaders THEN roots ELSE
               roots \cup (IF "A" \in roots THEN {"R"} \cup (IF reads["B"] THEN {"B"} ELSE {}) ELSE {})
                     \cup (IF "B" \in roots /\ reads["A"] THEN {"A", "R"} ELSE {})
         dirty == IF ~EditDirtiesReaders THEN r1 ELSE
                  r1 \cup (IF "A" \in r1 THEN {"R"} \cup (IF reads["B"] THEN {"B"} ELSE {}) ELSE {})
                     \cup (IF "B" \in r1 /\ reads["A"] THEN {"A", "R"} ELSE {}) IN
     IF Cycle
       THEN /\ shown' = [c \in Cells |->
                 IF c \notin dirty THEN shown[c]
                 ELSE IF c = "R" /\ ~KeepReaders THEN [v |-> HeldValue("A"), how |-> "calc"]
                 ELSE [v |-> HeldValue(c), how |-> "held"]]
            /\ members' = IF RecordMembers THEN dirty ELSE {}
       ELSE /\ shown' = [c \in Cells |-> IF c \in dirty THEN [v |-> Truth(c), how |-> "calc"] ELSE shown[c]]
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
\* P6 (liveness): edits are followed by a recalculation, and with no cycle left it leaves every
\* formula right.  (First written as []<>(pending = {}), which only repeats the fairness assumption.)
EditsAreCalculated ==
  []<>(pending = {} /\ (~Cycle => \A c \in Cells : shown[c].how = "calc" /\ shown[c].v = Truth(c)))
==========================================================================
