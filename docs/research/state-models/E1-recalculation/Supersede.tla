----------------------------- MODULE Supersede -----------------------------
(* Edits while a recalculation is in progress: the host's owner step            *)
(* (crates/calc-host/src/recalc.rs `step` 76-305, `has_pending_calculation`      *)
(* state.rs:687-702), the engine's commit (calc-engine edit.rs `commit_edit`     *)
(* 925-937: `contract.require_at`, `contract.write`), `supersede_recalc_scoped`  *)
(* (recalc.rs:1855-2008: candidates carried over when their certificate holds),  *)
(* `step`'s revision check (2047-2058) and `finish` (2996-3145: revision check,  *)
(* `contract.satisfy`, the pending set).                                         *)
(* Three formulas: n1 reads input i1, n2 reads n1, n3 reads input i2.            *)
EXTENDS Naturals, FiniteSets

CONSTANTS
  MaxEdits,
  SupersedeOnEdit,   \* TRUE: the code, a step first replaces work of an older revision (host recalc.rs:92)
  ReuseChecksCert,   \* TRUE: the code, a carried result needs a valid certificate (recalc.rs:1973)
  FinishChecksRev,   \* TRUE: the code, finish refuses work of an older revision (recalc.rs:3011)
  PendingChecksReq   \* TRUE: the code, a published formula stays pending unless its requirement
                     \* is satisfied (recalc.rs:3128-3135)

Nodes == {"n1", "n2", "n3"}
Inputs == {"i1", "i2"}
Pre(n) == IF n = "n1" THEN "i1" ELSE IF n = "n2" THEN "n1" ELSE "i2"   \* what n reads
Root(n) == IF n = "n3" THEN "i2" ELSE "i1"                             \* the input behind it
Readers(i) == IF i = "i1" THEN {"n1", "n2"} ELSE {"n3"}                \* dirty closure of an input
NoWork == [rev |-> 0, sched |-> {}, val |-> [n \in Nodes |-> 0], cert |-> [n \in Nodes |-> 0],
           saw |-> [n \in Nodes |-> 0], staged |-> {}]

VARIABLES
  rev,        \* the model's revision
  epoch,      \* contract.advance()
  inVer,      \* input -> the epoch of its last write (what its value is, in the model)
  required, satisfied,   \* node -> requirement epochs (contract.requirement)
  pending,    \* state.pending
  pubVal,     \* node -> the input version its published value was computed from (0: none)
  pubRev,     \* host.published
  work,       \* the recalculation in progress, or NoWork
  edits

vars == <<rev, epoch, inVer, required, satisfied, pending, pubVal, pubRev, work, edits>>

Init ==
  /\ rev = 1 /\ epoch = 1 /\ inVer = [i \in Inputs |-> 1]
  /\ required = [n \in Nodes |-> 1] /\ satisfied = [n \in Nodes |-> 0]
  /\ pending = Nodes /\ pubVal = [n \in Nodes |-> 0] /\ pubRev = 0 /\ work = NoWork /\ edits = 0

\* an authored edit of an input is committed (command.rs dispatch, edit.rs commit_edit)
Edit(i) ==
  /\ edits < MaxEdits /\ edits' = edits + 1
  /\ rev' = rev + 1 /\ epoch' = epoch + 1
  /\ inVer' = [inVer EXCEPT ![i] = epoch + 1]
  /\ required' = [n \in Nodes |-> IF n \in Readers(i) THEN epoch + 1 ELSE required[n]]
  /\ pending' = pending \cup Readers(i)
  /\ UNCHANGED <<satisfied, pubVal, pubRev, work>>

\* what a certificate needs to hold now: the node's own requirement and what it read
\* (certificate_valid: stamp.certification.required, span versions of its dependencies)
SawNow(n) == IF Pre(n) \in Inputs THEN inVer[Pre(n)] ELSE required[Pre(n)]
CertValid(w, n) == w.cert[n] = required[n] /\ w.saw[n] = SawNow(n)

\* host step with no work in progress: begin_recalc admits the pending formulas
Begin ==
  /\ work = NoWork /\ pending # {}
  /\ work' = [NoWork EXCEPT !.rev = rev, !.sched = pending]
  /\ UNCHANGED <<rev, epoch, inVer, required, satisfied, pending, pubVal, pubRev, edits>>

\* host step with work of an older revision: supersede_recalc; staged results whose
\* certificate holds are staged in the successor, the rest are rejected
Supersede ==
  /\ SupersedeOnEdit /\ work # NoWork /\ work.rev # rev
  /\ LET kept == {n \in work.staged : n \in pending /\ (ReuseChecksCert => CertValid(work, n))} IN
     work' = [rev |-> rev, sched |-> pending,
              val |-> [n \in Nodes |-> IF n \in kept THEN work.val[n] ELSE 0],
              cert |-> [n \in Nodes |-> IF n \in kept THEN required[n] ELSE 0],
              saw |-> [n \in Nodes |-> IF n \in kept THEN work.saw[n] ELSE 0],
              staged |-> kept]
  /\ UNCHANGED <<rev, epoch, inVer, required, satisfied, pending, pubVal, pubRev, edits>>

\* engine step: one formula is evaluated, after the formula it reads when that one is admitted
\* (step refuses to evaluate against a state that has moved on, recalc.rs:2047-2058)
Eval(n) ==
  /\ work # NoWork /\ (SupersedeOnEdit => work.rev = rev)
  /\ n \in work.sched \ work.staged
  /\ Pre(n) \in Nodes /\ Pre(n) \in work.sched => Pre(n) \in work.staged
  /\ LET v == IF Pre(n) \in Inputs THEN inVer[Pre(n)]
              ELSE IF Pre(n) \in work.staged THEN work.val[Pre(n)] ELSE pubVal[Pre(n)] IN
     work' = [work EXCEPT !.val[n] = v, !.cert[n] = required[n], !.saw[n] = SawNow(n),
                          !.staged = @ \cup {n}]
  /\ UNCHANGED <<rev, epoch, inVer, required, satisfied, pending, pubVal, pubRev, edits>>

\* finish: publish every staged result, satisfy its requirement with the stamp's, and keep
\* pending only what is still required
Finish ==
  /\ work # NoWork /\ work.sched = work.staged
  /\ FinishChecksRev => work.rev = rev
  /\ pubVal' = [n \in Nodes |-> IF n \in work.staged THEN work.val[n] ELSE pubVal[n]]
  /\ satisfied' = [n \in Nodes |-> IF n \in work.staged THEN work.cert[n] ELSE satisfied[n]]
  /\ pending' = {n \in pending : n \notin work.staged \/ (PendingChecksReq /\ required[n] # work.cert[n])}
  /\ pubRev' = work.rev /\ work' = NoWork
  /\ UNCHANGED <<rev, epoch, inVer, required, edits>>

Next == Begin \/ Supersede \/ Finish \/ \E i \in Inputs : Edit(i) \/ \E n \in Nodes : Eval(n)
Spec == Init /\ [][Next]_vars /\ WF_vars(Begin) /\ WF_vars(Supersede) /\ WF_vars(Finish)
        /\ \A n \in Nodes : WF_vars(Eval(n))

--------------------------------------------------------------------------
\* P1: a formula that is not pending shows the value of the inputs as they are now: no
\*     edit is lost, and nothing computed before an edit is shown as current after it.
CleanMeansCurrent == \A n \in Nodes : n \notin pending => pubVal[n] = inVer[Root(n)]
\* P2: a formula leaves the pending set only with its requirement satisfied.
CleanMeansSatisfied == \A n \in Nodes : n \notin pending => satisfied[n] = required[n]
\* P3 (liveness): once the edits stop, every formula is calculated.
EventuallyCurrent == <>[](pending = {} /\ work = NoWork)
==========================================================================
