----------------------------- MODULE Recursion -----------------------------
(* LAMBDA calls and defined names nested in one evaluation: the two limits and  *)
(* the counters across a suspension (crates/calc-fml/src/eval/run.rs:            *)
(* MAX_CALL_DEPTH 164, RECURSION_BUDGET 171, check_depth 2338, prepare_closure   *)
(* 2505-2545, Instruction::Name 1288-1313, child_slice 2406-2451).  The formula  *)
(* is the worst one: every body calls again, CallsPerBody times, with no base    *)
(* case.                                                                         *)
EXTENDS Naturals, Sequences

CONSTANTS
  MaxDepth,       \* MAX_CALL_DEPTH (64 in the code)
  Budget,         \* RECURSION_BUDGET (16,383)
  CallCost,       \* CALL_COST (3); a LAMBDA argument adds CALLABLE_ARGUMENT_COST (1)
  CallsPerBody,   \* call sites in a body (a block is finite)
  MaxWaits,       \* suspensions on a pending input
  CheckDepth,     \* TRUE: the code, check_depth before a LAMBDA call or a name. FALSE: mutation
  RestoreOnYield, \* TRUE: the code, child_slice takes depth and budget back when a child yields
  RestoreOnFault  \* TRUE: the code, child_slice takes them back when its block faults (2437-2438)

VARIABLES
  chain,   \* the retained child cursors, outermost first: [cost, calls made by this body]
  depth,   \* EvalRun.depth
  budget,  \* EvalRun.budget
  status,  \* "running" | "suspended" | "value" | "fault"
  rootCalls, waits,
  spin     \* ghost, only without the depth check: flips for each further level of an endless descent

vars == <<chain, depth, budget, status, rootCalls, waits, spin>>

RECURSIVE Sum(_)
Sum(s) == IF s = <<>> THEN 0 ELSE s[1].cost + Sum(Tail(s))
Pop(s) == SubSeq(s, 1, Len(s) - 1)
Made == IF chain = <<>> THEN rootCalls ELSE chain[Len(chain)].made
Bump == IF chain = <<>> THEN <<chain, rootCalls + 1>>
        ELSE <<[chain EXCEPT ![Len(chain)].made = @ + 1], rootCalls>>

Init == /\ chain = <<>> /\ depth = 0 /\ budget = 0 /\ status = "running" /\ rootCalls = 0 /\ waits = MaxWaits
        /\ spin = 0

\* Instruction::Invoke of a closure: over the budget the call is the value #NUM! and its
\* caller goes on; too deep, the evaluation is refused; else a child frame (child_slice)
CallLambda(cost) ==
  /\ status = "running" /\ Made < CallsPerBody
  /\ IF budget + cost > Budget
       THEN /\ chain' = Bump[1] /\ rootCalls' = Bump[2] /\ UNCHANGED <<depth, budget, status>>
       ELSE IF CheckDepth /\ depth >= MaxDepth
         THEN /\ status' = "fault" /\ chain' = <<>> /\ UNCHANGED rootCalls
              /\ IF RestoreOnFault THEN depth' = 0 /\ budget' = 0 ELSE UNCHANGED <<depth, budget>>
         ELSE /\ chain' = Append(Bump[1], [cost |-> cost, made |-> 0]) /\ rootCalls' = Bump[2]
              /\ depth' = depth + 1 /\ budget' = budget + cost /\ UNCHANGED status
  /\ UNCHANGED <<waits, spin>>

\* Instruction::Name: a defined name's formula in a frame of its own, at no budget cost
UseName ==
  /\ status = "running" /\ Made < CallsPerBody
  /\ IF CheckDepth /\ depth >= MaxDepth
       THEN /\ status' = "fault" /\ chain' = <<>> /\ UNCHANGED rootCalls
            /\ IF RestoreOnFault THEN depth' = 0 /\ budget' = 0 ELSE UNCHANGED <<depth, budget>>
            /\ UNCHANGED spin
       ELSE IF ~CheckDepth /\ depth > MaxDepth
         \* names cost no budget: without the depth check the descent has no end.  The model
         \* stops counting the levels and keeps the step visible in `spin`
         THEN /\ spin' = 1 - spin /\ UNCHANGED <<chain, rootCalls, depth, budget, status>>
         ELSE /\ chain' = Append(Bump[1], [cost |-> 0, made |-> 0]) /\ rootCalls' = Bump[2]
              /\ depth' = depth + 1 /\ UNCHANGED <<budget, status, spin>>
  /\ UNCHANGED waits

\* the body made all its calls: its block ends, child_slice gives depth and budget back
Return ==
  /\ status = "running" /\ chain # <<>> /\ Made = CallsPerBody
  /\ depth' = depth - 1 /\ budget' = budget - chain[Len(chain)].cost
  /\ chain' = Pop(chain)
  /\ UNCHANGED <<status, rootCalls, waits, spin>>

Finish ==
  /\ status = "running" /\ chain = <<>> /\ rootCalls = CallsPerBody
  /\ status' = "value" /\ UNCHANGED <<chain, depth, budget, rootCalls, waits, spin>>

\* a read of a pending input: every child_slice returns Ok(false), the cursors stay
Yield ==
  /\ status = "running" /\ chain # <<>> /\ waits > 0 /\ waits' = waits - 1
  /\ status' = "suspended"
  /\ IF RestoreOnYield THEN depth' = 0 /\ budget' = 0 ELSE UNCHANGED <<depth, budget>>
  /\ UNCHANGED <<chain, rootCalls, spin>>

\* the producer is done: the retained cursors are entered again, one child_slice each
Resume ==
  /\ status = "suspended" /\ status' = "running"
  /\ depth' = depth + Len(chain) /\ budget' = budget + Sum(chain)
  /\ UNCHANGED <<chain, rootCalls, waits, spin>>

Next == UseName \/ Return \/ Finish \/ Yield \/ Resume \/ \E c \in {CallCost, CallCost + 1} : CallLambda(c)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)

--------------------------------------------------------------------------
TypeOK == depth \in 0..(2 * MaxDepth + 2) /\ budget \in 0..(3 * Budget) /\ waits \in 0..MaxWaits
\* P1: the nesting never passes MAX_CALL_DEPTH and the calls in progress never pass the budget.
WithinLimits == depth <= MaxDepth /\ budget <= Budget
\* P2: the counters are those of the frames in progress, also after a suspension.
CountersMatchFrames == status = "running" => (depth = Len(chain) /\ budget = Sum(chain))
\* P3: an evaluation that is over left nothing behind.
EndsClean == status \in {"value", "fault"} => (depth = 0 /\ budget = 0 /\ chain = <<>>)
\* P4 (liveness): recursion with no base case ends with a value (#NUM! inside) or is refused.
EndsOrReports == <>(status \in {"value", "fault"})
==========================================================================
