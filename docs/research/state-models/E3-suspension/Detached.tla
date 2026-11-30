------------------------------- MODULE Detached -------------------------------
(* A retained calculation that no cell holds: the selected name's                *)
(* `NameCalculationWork` (crates/calc-engine/src/detached_work.rs: begin 83-152, *)
(* `advance` 250-405 with its expiry check 263-290, `complete` 192-246, `cancel` *)
(* 179, `expire` 185).  "Edits, publication, input changes, reload or a          *)
(* different numeric mode expire it before further user code can enter."         *)
EXTENDS Naturals

CONSTANTS
  Kinds,          \* what can change under it: {"revision", "results", "inputs", "semantic", "callables", "numeric"}
  MaxChanges, MaxQuanta,
  Unchecked,      \* kinds advance() does not compare (the code: none)
  GuardTerminal,  \* TRUE: the code, cancel and expire do nothing once a result exists (179-190)
  RefuseWaits     \* TRUE: the code, a quantum that would wait for a producer or a provider ends the
                  \* work with a refusal (389-398).  FALSE: the work parks, and no cell resumes it

VARIABLES
  ver,        \* kind -> the owner's current version
  cap,        \* kind -> the version the work captured when it began
  phase,      \* "none" | "calculating" | "ready" (| "parked", only in the RefuseWaits mutation)
  outcome,    \* "none" | "value" | "refused" | "expired" | "cancelled"
  quanta, changes,
  completes,     \* ghost: times complete() ran
  enteredStale   \* ghost: user code was entered after something changed under the work

vars == <<ver, cap, phase, outcome, quanta, changes, completes, enteredStale>>

Init ==
  /\ ver = [k \in Kinds |-> 0] /\ cap = [k \in Kinds |-> 0] /\ phase = "none" /\ outcome = "none"
  /\ quanta = 0 /\ changes = 0 /\ completes = 0 /\ enteredStale = FALSE

Stale == \E k \in Kinds : cap[k] # ver[k]
Seen == \E k \in Kinds \ Unchecked : cap[k] # ver[k]
Complete(o) == phase' = "ready" /\ outcome' = o /\ completes' = completes + 1

Begin == /\ phase = "none" /\ phase' = "calculating" /\ cap' = ver
         /\ UNCHANGED <<ver, outcome, quanta, changes, completes, enteredStale>>

\* an edit, a publication, an input event, a reload, another numeric mode
Change(k) == /\ changes < MaxChanges /\ changes' = changes + 1 /\ ver' = [ver EXCEPT ![k] = @ + 1]
             /\ UNCHANGED <<cap, phase, outcome, quanta, completes, enteredStale>>

\* advance(): expire when anything it captured moved; else run one quantum, which may enter
\* user code, and then yield, finish, or be refused (a producer or provider it would wait for)
Advance(o) ==
  /\ phase = "calculating"
  /\ IF Seen
       THEN Complete("expired") /\ UNCHANGED <<quanta, enteredStale>>
       ELSE /\ enteredStale' = (enteredStale \/ Stale)
            /\ quanta' = quanta + 1
            /\ IF o = "yield" /\ quanta + 1 < MaxQuanta
                 THEN UNCHANGED <<phase, outcome, completes>>
                 ELSE IF o = "refused" /\ ~RefuseWaits
                   THEN phase' = "parked" /\ UNCHANGED <<outcome, completes>>
                   ELSE Complete(IF o = "refused" THEN "refused" ELSE "value")
  /\ UNCHANGED <<ver, cap, changes>>

Cancel ==
  /\ phase # "none" /\ (GuardTerminal => outcome = "none")
  /\ Complete("cancelled")
  /\ UNCHANGED <<ver, cap, quanta, changes, enteredStale>>

Next == Begin \/ Cancel \/ \E k \in Kinds : Change(k) \/ \E o \in {"yield", "value", "refused"} : Advance(o)
Spec == Init /\ [][Next]_vars /\ WF_vars(\E o \in {"yield", "value", "refused"} : Advance(o))

--------------------------------------------------------------------------
\* P1: no user code is entered after an edit, a publication, an input change or a reload.
NoUserCodeAfterAChange == ~enteredStale
\* P2: the work has one terminal result.
OneTerminalResult == completes <= 1
\* P3 (liveness): a begun calculation reaches a result.
ReachesAResult == (phase = "calculating") ~> (phase = "ready")
==========================================================================
