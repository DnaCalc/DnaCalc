----------------------------- MODULE AsyncReturn -----------------------------
(* One formula that calls an asynchronous function: the token it parks on, the   *)
(* provider's return, edits meanwhile.  crates/calc-engine/src/recalc.rs `apply` *)
(* Attempt::AwaitExternal (2250-2293: the AsyncToken, `async_waits`,             *)
(* `suspended`), `RecalcWork::accept_async` (6883-6968), `is_waiting_external`   *)
(* (6869); external.rs `AsyncReturns::observe` and `deliver` (54-127);           *)
(* calc-host recalc.rs `step` (76-305, supersession at 92), `complete_async`     *)
(* (356-370), state.rs `has_pending_calculation` (687-702).  Contract:           *)
(* docs/architecture/RECALC_CONTRACT.md 3.4.                                     *)
EXTENDS Naturals, FiniteSets

CONSTANTS
  MaxEdits, MaxCalls,
  Returns,          \* what a provider may return: a subset of {"ok", "missing"}
  CheckRevision,    \* TRUE: the code, accept_async refuses when the model moved on (6898-6906)
  CheckIdentity,    \* TRUE: the code, the held token and the command must match (6895, external.rs:97, 113)
  RevokeOnSupersede, \* TRUE: the code, a superseded command's tokens are revoked (external.rs:63-71)
  MaxResends,        \* times a provider sends an answer again
  DuplicateGuards    \* TRUE: the code, a consumed token is a Duplicate (external.rs:98-108) and
                     \* accept_async needs the node still in async_waits (recalc.rs:6891-6894)

NoWork == [rev |-> 0, cmd |-> 0, tok |-> 0, parked |-> FALSE, got |-> FALSE, done |-> FALSE]
Toks == 1..MaxCalls

VARIABLES
  rev,          \* the model's revision
  pending,      \* the formula is dirty (state.pending)
  work,         \* host.work: [rev, cmd, tok: the token in async_waits, parked, got: a return was
                \*            accepted, done: the formula has its result]
  nextCmd,
  issued,       \* tokens issued so far (each is one call of the provider)
  ledger,       \* AsyncReturns: token -> [cmd, rev: revision at issue, state: "none" | "pending" |
                \*                         "consumed" | "revoked"]
  outstanding,  \* calls the provider has not answered yet
  pubRev,       \* host.published
  edits, resends,
  staleAccept,  \* ghost: a return was accepted by a calculation other than the one that asked,
                \*        or after the model had moved on
  doubleAccept  \* ghost: a token was accepted twice

vars == <<rev, pending, work, nextCmd, issued, ledger, outstanding, pubRev, edits, resends, staleAccept, doubleAccept>>

Init ==
  /\ rev = 1 /\ pending = TRUE /\ work = NoWork /\ nextCmd = 1 /\ issued = 0
  /\ ledger = [t \in Toks |-> [cmd |-> 0, rev |-> 0, state |-> "none"]]
  /\ outstanding = {} /\ pubRev = 0 /\ edits = 0 /\ resends = 0 /\ staleAccept = FALSE /\ doubleAccept = FALSE

Revoke(cmd) == [t \in Toks |-> IF ledger[t].cmd = cmd /\ ledger[t].state = "pending"
                               THEN [ledger[t] EXCEPT !.state = "revoked"] ELSE ledger[t]]

\* an authored edit is committed; the work in progress is replaced at the next owner step
Edit ==
  /\ edits < MaxEdits /\ edits' = edits + 1 /\ rev' = rev + 1 /\ pending' = TRUE /\ UNCHANGED resends
  /\ UNCHANGED <<work, nextCmd, issued, ledger, outstanding, pubRev, staleAccept, doubleAccept>>

\* host step, no work: begin_recalc
Begin ==
  /\ work = NoWork /\ pending
  /\ work' = [NoWork EXCEPT !.rev = rev, !.cmd = nextCmd] /\ nextCmd' = nextCmd + 1
  /\ UNCHANGED <<rev, pending, issued, ledger, outstanding, pubRev, edits, resends, staleAccept, doubleAccept>>

\* host step, work of an older revision: supersede; AsyncReturns::observe revokes its tokens
Supersede ==
  /\ work # NoWork /\ work.rev # rev
  /\ ledger' = IF RevokeOnSupersede THEN Revoke(work.cmd) ELSE ledger
  /\ work' = [NoWork EXCEPT !.rev = rev, !.cmd = nextCmd] /\ nextCmd' = nextCmd + 1
  /\ UNCHANGED <<rev, pending, issued, outstanding, pubRev, edits, resends, staleAccept, doubleAccept>>

\* engine step: the formula runs up to its async call and parks (Attempt::AwaitExternal)
Call ==
  /\ work # NoWork /\ work.rev = rev /\ ~work.parked /\ ~work.got /\ ~work.done /\ issued < MaxCalls
  /\ issued' = issued + 1
  /\ ledger' = [ledger EXCEPT ![issued + 1] = [cmd |-> work.cmd, rev |-> rev, state |-> "pending"]]
  /\ outstanding' = outstanding \cup {issued + 1}
  /\ work' = [work EXCEPT !.tok = issued + 1, !.parked = TRUE]
  /\ UNCHANGED <<rev, pending, nextCmd, pubRev, edits, resends, staleAccept, doubleAccept>>

\* the provider answers: HostState::complete_async -> AsyncReturns::deliver -> accept_async
Return(t, v) ==
  /\ t \in outstanding /\ outstanding' = outstanding \ {t}
  /\ IF ledger[t].state = "revoked" \/ (DuplicateGuards /\ ledger[t].state # "pending")
       THEN UNCHANGED <<ledger, work, staleAccept, doubleAccept>>   \* Duplicate, or Rejected(Revoked)
       ELSE IF work # NoWork /\ (DuplicateGuards => work.parked)
               /\ (CheckIdentity => (work.cmd = ledger[t].cmd /\ work.tok = t))
               /\ (CheckRevision => work.rev = rev)
               /\ v = "ok"
         THEN /\ ledger' = [ledger EXCEPT ![t].state = "consumed"]
              /\ work' = [work EXCEPT !.parked = FALSE, !.got = TRUE, !.done = FALSE]
              /\ staleAccept' = (staleAccept \/ work.cmd # ledger[t].cmd \/ ledger[t].rev # rev)
              /\ doubleAccept' = (doubleAccept \/ work.got)
         ELSE \* Rejected(reason): the record is revoked, "model, cache and activation unchanged"
              /\ ledger' = [ledger EXCEPT ![t].state = "revoked"]
              /\ UNCHANGED <<work, staleAccept, doubleAccept>>
  /\ UNCHANGED <<rev, pending, nextCmd, issued, pubRev, edits, resends>>

\* the provider sends an answer it already gave once more
Resend(t) ==
  /\ resends < MaxResends /\ resends' = resends + 1
  /\ ledger[t].state \in {"consumed", "revoked"} /\ t \notin outstanding
  /\ outstanding' = outstanding \cup {t}
  /\ UNCHANGED <<rev, pending, work, nextCmd, issued, ledger, pubRev, edits, staleAccept, doubleAccept>>

\* engine step: the accepted return resumes the same activation, which completes
Resume ==
  /\ work # NoWork /\ work.rev = rev /\ work.got /\ ~work.done
  /\ work' = [work EXCEPT !.done = TRUE]
  /\ UNCHANGED <<rev, pending, nextCmd, issued, ledger, outstanding, pubRev, edits, resends, staleAccept, doubleAccept>>

\* host step: finish publishes
Finish ==
  /\ work # NoWork /\ work.rev = rev /\ work.done
  /\ pubRev' = rev /\ pending' = FALSE /\ work' = NoWork
  /\ UNCHANGED <<rev, nextCmd, issued, ledger, outstanding, edits, resends, staleAccept, doubleAccept>>

Next == Edit \/ Begin \/ Supersede \/ Call \/ Resume \/ Finish
        \/ \E t \in Toks, v \in Returns : Return(t, v)
        \/ \E t \in Toks : Resend(t)
Spec == /\ Init /\ [][Next]_vars
        /\ WF_vars(Begin) /\ WF_vars(Supersede) /\ WF_vars(Call) /\ WF_vars(Resume) /\ WF_vars(Finish)
        /\ WF_vars(\E t \in Toks, v \in Returns : Return(t, v))

--------------------------------------------------------------------------
\* P1: a return is delivered only to the calculation that asked, at the revision it asked at:
\*     nothing a provider computed before an edit resumes a formula after it.
NoStaleReturnAccepted == ~staleAccept
\* P2: a token is accepted at most once.
AcceptedOnce == ~doubleAccept
\* P3 (liveness): once every provider call is answered and the edits are over, the calculation
\*     finishes, or (the call budget of the model spent) at least does not sit parked on a
\*     token nobody can answer.
NoParkedForever == <>[](work.parked => work.tok \in outstanding)
==========================================================================
