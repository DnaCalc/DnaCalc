------------------------------ MODULE InCellWait ------------------------------
(* A formula that reads a cell not yet calculated: the wait at the reading       *)
(* instruction.  crates/calc-fml/src/eval/run.rs `ResumePoint` (221), the wait   *)
(* decision in `block_slice` (1321-1348), `waits_for_inputs` (235); the engine's *)
(* fallback and refusal in calc-engine recalc.rs `evaluate_unstamped`            *)
(* (6414-6430).  Design: docs/architecture/EVALUATOR_SUSPENSION.md 3 and 6.      *)
(* The formula is any sequence of Len instructions, each one of: push an         *)
(* operand; call a user function; an eager call that takes two operands and may  *)
(* enter a user function, read a cell (ready or pending), or both in either      *)
(* order.                                                                        *)
EXTENDS Naturals, Sequences

CONSTANTS
  Len,              \* instructions of the formula
  MaxPending,       \* reads that meet a pending producer
  CheckUserCalls,   \* TRUE: the code, no wait when a user function ran since the instruction started
  RewindOne,        \* TRUE: the code, `cursor.at = at - 1`. FALSE: mutation, back to the start
  RefuseEffectful   \* TRUE: the code, the fallback refuses a formula that has entered a user function

Kinds == {"push", "ucall", "pure", "read", "effect_read", "read_effect"}

VARIABLES
  prog,     \* the formula: a sequence of Kinds, chosen at the start
  at,       \* the cursor
  depth,    \* operand stack depth
  calls,    \* user-function calls made in this evaluation (effects.calls)
  runs,     \* ghost: instruction -> times it ran to completion
  entered,  \* ghost: instruction -> times its user function was entered
  phase,    \* inside an eager call: 0 not started, 1 after its first half
  rp,       \* ResumePoint: [depth, calls] when the instruction started
  pendingLeft, done,
  status    \* "run" | "value" | "refused" | "restart"

vars == <<prog, at, depth, calls, runs, entered, phase, rp, pendingLeft, done, status>>

Init ==
  /\ prog \in [1..Len -> Kinds]
  /\ at = 1 /\ depth = 0 /\ calls = 0
  /\ runs = [i \in 1..Len |-> 0] /\ entered = [i \in 1..Len |-> 0]
  /\ phase = 0 /\ rp = [depth |-> 0, calls |-> 0] /\ pendingLeft = MaxPending /\ done = {}
  /\ status = "run"

K == prog[at]
Step(newDepth) ==
  /\ runs' = [runs EXCEPT ![at] = @ + 1] /\ at' = at + 1 /\ depth' = newDepth /\ phase' = 0
  /\ rp' = [depth |-> newDepth, calls |-> calls']
\* an eager call reads its two operands in place and replaces them by its result when it completes
CallDone == Step(IF depth >= 2 THEN depth - 1 ELSE 1)
Enter == calls' = calls + 1 /\ entered' = [entered EXCEPT ![at] = @ + 1]

Push == /\ status = "run" /\ at <= Len /\ K = "push"
        /\ UNCHANGED <<calls, entered>> /\ Step(depth + 1)
        /\ UNCHANGED <<prog, pendingLeft, done, status>>
UCall == /\ status = "run" /\ at <= Len /\ K = "ucall"
         /\ Enter /\ Step(depth + 1)
         /\ UNCHANGED <<prog, pendingLeft, done, status>>
Pure == /\ status = "run" /\ at <= Len /\ K = "pure"
        /\ UNCHANGED <<calls, entered>> /\ CallDone
        /\ UNCHANGED <<prog, pendingLeft, done, status>>

\* the first half of a call that does two things: its user function, or a read that finds the
\* producer calculated
FirstHalf ==
  /\ status = "run" /\ at <= Len /\ phase = 0 /\ K \in {"effect_read", "read_effect"}
  /\ IF K = "effect_read" THEN Enter ELSE UNCHANGED <<calls, entered>>
  /\ phase' = 1
  /\ UNCHANGED <<prog, at, depth, runs, rp, pendingLeft, done, status>>

\* a read that finds its producer calculated; the call completes (with its user function after
\* the read, when it has one)
ReadReady ==
  /\ status = "run" /\ at <= Len
  /\ ((K = "read" /\ phase = 0) \/ (K = "effect_read" /\ phase = 1) \/ (K = "read_effect" /\ phase = 1))
  /\ IF K = "read_effect" THEN Enter ELSE UNCHANGED <<calls, entered>>
  /\ CallDone
  /\ UNCHANGED <<prog, pendingLeft, done, status>>

\* a read that meets a pending producer: MissingInput.  The instruction waits when no user
\* function ran since it started (and its operands are where it found them); otherwise the
\* evaluation ends, and the engine starts it again only if it entered no user function at all.
ReadPending ==
  /\ status = "run" /\ at <= Len /\ pendingLeft > 0 /\ at \notin done
  /\ ((K = "read" /\ phase = 0) \/ (K = "effect_read" /\ phase = 1) \/ (K = "read_effect" /\ phase = 0))
  /\ pendingLeft' = pendingLeft - 1 /\ done' = done \cup {at}
  /\ IF (CheckUserCalls => calls = rp.calls) /\ depth = rp.depth
       THEN /\ status' = "run" /\ phase' = 0
            /\ at' = IF RewindOne THEN at ELSE 1
            /\ depth' = IF RewindOne THEN depth ELSE 0
            /\ rp' = IF RewindOne THEN rp ELSE [depth |-> 0, calls |-> calls]
       ELSE /\ status' = IF RefuseEffectful /\ calls > 0 THEN "refused" ELSE "restart"
            /\ UNCHANGED <<at, depth, phase, rp>>
  /\ UNCHANGED <<prog, calls, runs, entered>>

\* the engine's fallback (Attempt::Waits): the formula is evaluated again from its start
Restart ==
  /\ status = "restart"
  /\ status' = "run" /\ at' = 1 /\ depth' = 0 /\ phase' = 0 /\ rp' = [depth |-> 0, calls |-> calls]
  /\ runs' = [i \in 1..Len |-> 0]
  /\ UNCHANGED <<prog, calls, entered, pendingLeft, done>>

Finish == /\ status = "run" /\ at = Len + 1 /\ status' = "value"
          /\ UNCHANGED <<prog, at, depth, calls, runs, entered, phase, rp, pendingLeft, done>>

Next == Push \/ UCall \/ Pure \/ FirstHalf \/ ReadReady \/ ReadPending \/ Restart \/ Finish
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)

--------------------------------------------------------------------------
\* P1: a user function is entered at most once per occurrence, wait or no wait.
EffectsAtMostOnce == \A i \in 1..Len : entered[i] <= 1
\* P2: nothing before the waiting instruction runs again.
PrefixRunsOnce == \A i \in 1..Len : runs[i] <= 1
\* P3 (liveness): the evaluation ends with a value or a typed refusal.
Ends == <>(status \in {"value", "refused"})
==========================================================================
