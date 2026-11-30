---------------------------- MODULE Spec ----------------------------
(* The standing fuzz sweep: ~/codex-runs/sweep/run.sh looping over              *)
(* `cargo xtask fuzz sweep --runs N --tracker ...`                              *)
(* (tools/xtask-harness/src/fuzz/sweep.rs, fn execute, lines 966-1135).         *)
(* Disk state survives a pass; in-memory state is rebuilt by the restart scan.  *)
EXTENDS Naturals, FiniteSets

CONSTANTS
  Fns,               \* functions in docs/fuzz/order.tsv
  MaxSeq,            \* highest run directory the model creates
  Runs,              \* --runs: closed runs per pass
  MaxFailed,         \* MAX_FAILED_ATTEMPTS (3 in the code)
  MaxFilingFailures, \* MAX_FILING_FAILURES (2)
  BackoffBase,       \* BASE_BACKOFF_RUNS (4 in the code)
  MaxTransient,      \* budget of transient infrastructure errors (environment)
  MaxBreaks,         \* budget of times the tracker clone breaks (environment)
  MaxKills,          \* budget of kills of a running pass (environment)
  MaxPauses,         \* budget of owner PAUSE touches (environment)
  MaxOutages,        \* budget of times the broker socket goes away (environment)
  EchoResetsStatus,  \* TRUE: run.sh as written, `echo "$(date -Is) ... exit $?"`
  ConnectErrorCounted, \* TRUE: the code, "touchstone connect failed: No such file" is not in
                     \* is_transient_infra_error (sweep.rs:232) and counts towards giving up
  CheckStalled,      \* TRUE: the code; FALSE: mutation, no STALLED check at the loop head
  Dedup              \* TRUE: the code; FALSE: mutation, no external_ref check before br create

None == "none"
VARIABLES
  runs,            \* disk: run directory n -> [fn, st, fails, filed, consec, until]
  stalled,         \* disk: the STALLED file exists
  filingFailures,  \* disk: the filing-failures counter
  pause,           \* disk: the PAUSE file exists
  beads,           \* tracker: number of cluster beads created for run n
  pc, seq, ran,    \* the pass: where it is, `sequence`, `ran`
  exitCode,        \* exit status of the last finished pass (2 = none yet)
  logged,          \* what run.sh wrote in "sweep pass end exit N" (2 = nothing yet)
  trackerBroken,   \* environment: filing fails while TRUE
  brokerDown,      \* environment: the Touchstone broker's socket does not exist
  budget           \* environment: remaining [transient, breaks, kills, pauses, outages]

vars == <<runs, stalled, filingFailures, pause, beads, pc, seq, ran, exitCode, logged,
          trackerBroken, brokerDown, budget>>

Seqs == 1..MaxSeq
MaxBackoff == 2 * BackoffBase
EmptyRun == [fn |-> None, st |-> "none", fails |-> 0, own |-> 0, filed |-> FALSE, consec |-> 0, until |-> 0]

TypeOK ==
  /\ runs \in [Seqs -> [fn : Fns \cup {None}, st : {"none", "open", "done", "gaveup"},
                        fails : 0..MaxFailed, own : 0..MaxFailed, filed : BOOLEAN, consec : 0..MaxSeq,
                        until : 0..(MaxSeq + MaxBackoff)]]
  /\ stalled \in BOOLEAN /\ pause \in BOOLEAN /\ trackerBroken \in BOOLEAN /\ brokerDown \in BOOLEAN
  /\ filingFailures \in 0..MaxFilingFailures
  /\ beads \in [Seqs -> 0..3]
  /\ pc \in {"idle", "head", "file", "mark", "limit", "pick", "attempt", "failed", "exited"}
  /\ seq \in 1..(MaxSeq + MaxBackoff + 1)
  /\ ran \in 0..Runs
  /\ exitCode \in 0..2 /\ logged \in 0..2
  /\ budget \in [transient : 0..MaxTransient, breaks : 0..MaxBreaks,
                 kills : 0..MaxKills, pauses : 0..MaxPauses, outages : 0..MaxOutages]

Max(S) == CHOOSE x \in S : \A y \in S : y <= x
Closed(n) == runs[n].st \in {"done", "gaveup"}
\* What the restart scan (sweep.rs:997-1015) and the in-pass updates keep in
\* `last`, `give_ups`, `backoff_until` and `pending`: all derivable from disk.
LastOf(f) == LET S == {n \in Seqs : runs[n].fn = f /\ Closed(n)} IN IF S = {} THEN 0 ELSE Max(S)
GiveUps(f) == IF LastOf(f) # 0 /\ runs[LastOf(f)].st = "gaveup" THEN runs[LastOf(f)].consec ELSE 0
Until(f) == IF LastOf(f) # 0 /\ runs[LastOf(f)].st = "gaveup" THEN runs[LastOf(f)].until ELSE 0
Pending == {n \in Seqs : runs[n].st = "done" /\ ~runs[n].filed}
RestartSeq == LET D == {n \in Seqs : runs[n].st # "none"} IN
              IF D = {} THEN 1 ELSE IF Closed(Max(D)) THEN Max(D) + 1 ELSE Max(D)
\* backoff_runs_for (sweep.rs:202), shift capped at 1 in the model
Backoff(c) == IF c <= 1 THEN BackoffBase ELSE 2 * BackoffBase
\* ordered() (sweep.rs:163): ready before deferred, earliest retry, never visited, oldest
Deferred(f, s) == Until(f) > s
Before(f, g, s) ==
  LET uf == IF Deferred(f, s) THEN Until(f) ELSE 0
      ug == IF Deferred(g, s) THEN Until(g) ELSE 0 IN
  \/ ~Deferred(f, s) /\ Deferred(g, s)
  \/ Deferred(f, s) = Deferred(g, s) /\ uf < ug
  \/ Deferred(f, s) = Deferred(g, s) /\ uf = ug /\ LastOf(f) < LastOf(g)
First(s) == {f \in Fns : \A g \in Fns : ~Before(g, f, s)}  \* ties: priority, class, rank

Init ==
  /\ runs = [n \in Seqs |-> EmptyRun]
  /\ stalled = FALSE /\ filingFailures = 0 /\ pause = FALSE
  /\ beads = [n \in Seqs |-> 0]
  /\ pc = "idle" /\ seq = 1 /\ ran = 0 /\ exitCode = 2 /\ logged = 2
  /\ trackerBroken = FALSE /\ brokerDown = FALSE
  /\ budget = [transient |-> MaxTransient, breaks |-> MaxBreaks, kills |-> MaxKills,
               pauses |-> MaxPauses, outages |-> MaxOutages]

Exit(code) == pc' = "exited" /\ exitCode' = code

\* run.sh: next loop turn; execute() restart scan, sweep.rs:997-1015
StartPass ==
  /\ pc = "idle"
  /\ pc' = "head" /\ seq' = RestartSeq /\ ran' = 0 /\ exitCode' = 2 /\ logged' = 2
  /\ UNCHANGED <<runs, stalled, filingFailures, pause, beads, trackerBroken, budget, brokerDown>>

\* sweep.rs:1018-1020: STALLED ends the pass with an error
Head ==
  /\ pc = "head"
  /\ IF CheckStalled /\ stalled THEN Exit(1) ELSE pc' = "file" /\ UNCHANGED exitCode
  /\ UNCHANGED <<runs, stalled, filingFailures, pause, beads, seq, ran, logged, trackerBroken, budget, brokerDown>>

CreateBeads == beads' = [n \in Seqs |-> IF n \in Pending /\ (~Dedup \/ beads[n] = 0)
                                         THEN beads[n] + 1 ELSE beads[n]]
\* note_filing_failure (sweep.rs:830) then `return Err` (sweep.rs:1026-1029)
FilingFailed ==
  /\ filingFailures' = IF filingFailures >= MaxFilingFailures THEN filingFailures ELSE filingFailures + 1
  /\ stalled' = (stalled \/ filingFailures + 1 >= MaxFilingFailures)   \* counter saturates in the model
  /\ Exit(1)
\* file_clusters (sweep.rs:862-964) up to the push, sweep.rs:1021-1031
File ==
  /\ pc = "file"
  /\ \/ /\ Pending = {} \/ ~trackerBroken             \* nothing to file, or beads pushed
        /\ CreateBeads
        /\ pc' = "mark"
        /\ UNCHANGED <<stalled, filingFailures, exitCode, brokerDown>>
     \/ /\ Pending # {} /\ trackerBroken               \* fails before or after br create
        /\ (CreateBeads \/ UNCHANGED beads)
        /\ FilingFailed
  /\ UNCHANGED <<runs, pause, seq, ran, logged, trackerBroken, budget, brokerDown>>

\* sweep.rs:957-962 filed.json for every pending run, then note_filing_success
Mark ==
  /\ pc = "mark"
  /\ runs' = [n \in Seqs |-> IF n \in Pending THEN [runs[n] EXCEPT !.filed = TRUE] ELSE runs[n]]
  /\ filingFailures' = 0
  /\ pc' = "limit"
  /\ UNCHANGED <<stalled, pause, beads, seq, ran, exitCode, logged, trackerBroken, budget, brokerDown>>

\* sweep.rs:1033-1042: the --runs limit, then PAUSE; both end the pass with success
Limit ==
  /\ pc = "limit"
  /\ IF ran >= Runs \/ pause THEN Exit(0) ELSE pc' = "pick" /\ UNCHANGED exitCode
  /\ UNCHANGED <<runs, stalled, filingFailures, pause, beads, seq, ran, logged, trackerBroken, budget, brokerDown>>

\* record_give_up (sweep.rs:267-308): gave_up.json with the backoff
GiveUp(n) ==
  LET f == runs[n].fn
      c == GiveUps(f) + 1 IN
  runs' = [runs EXCEPT ![n] = [@ EXCEPT !.st = "gaveup", !.consec = c, !.until = n + Backoff(c)]]

\* sweep.rs:1043-1081: resume the open run, give up on it, jump over a backoff, or start a run
Pick ==
  /\ pc = "pick" /\ seq <= MaxSeq
  /\ \/ /\ runs[seq].st = "open" /\ runs[seq].fails >= MaxFailed     \* sweep.rs:1048
        /\ GiveUp(seq) /\ seq' = seq + 1 /\ ran' = ran + 1 /\ pc' = "head"
     \/ /\ runs[seq].st = "open" /\ runs[seq].fails < MaxFailed
        /\ pc' = "attempt" /\ UNCHANGED <<runs, seq, ran, brokerDown>>
     \/ /\ runs[seq].st = "none"
        /\ \E f \in First(seq) :
             IF Until(f) > seq
               THEN seq' = Until(f) /\ pc' = "head" /\ UNCHANGED <<runs, ran, brokerDown>>   \* sweep.rs:1070-1076
               ELSE /\ runs' = [runs EXCEPT ![seq] = [EmptyRun EXCEPT !.fn = f, !.st = "open"]]
                    /\ pc' = "attempt" /\ UNCHANGED <<seq, ran, brokerDown>>
  /\ UNCHANGED <<stalled, filingFailures, pause, beads, exitCode, logged, trackerBroken, budget, brokerDown>>

\* attempt_run succeeded (sweep.rs:1083-1093): done.json
AttemptOk ==
  /\ pc = "attempt" /\ ~brokerDown
  /\ runs' = [runs EXCEPT ![seq].st = "done"]
  /\ seq' = seq + 1 /\ ran' = ran + 1 /\ pc' = "head"
  /\ UNCHANGED <<stalled, filingFailures, pause, beads, exitCode, logged, trackerBroken, budget, brokerDown>>

\* a transient infrastructure error or PAUSE during the attempt (sweep.rs:1095-1098)
AttemptTransient ==
  /\ pc = "attempt"
  /\ \/ pause /\ UNCHANGED budget
     \/ budget.transient > 0 /\ budget' = [budget EXCEPT !.transient = @ - 1]
  /\ Exit(1)
  /\ UNCHANGED <<runs, stalled, filingFailures, pause, beads, seq, ran, logged, trackerBroken, brokerDown>>

\* attempt_run wrote interrupted.json with a counted error (sweep.rs:641-645)
AttemptFails ==
  /\ pc = "attempt" /\ ~brokerDown
  /\ runs' = [runs EXCEPT ![seq].fails = @ + 1, ![seq].own = @ + 1]
  /\ pc' = "failed"
  /\ UNCHANGED <<stalled, filingFailures, pause, beads, seq, ran, exitCode, logged, trackerBroken, budget, brokerDown>>

\* the broker socket is absent: "touchstone connect failed: No such file or directory"
\* (oracle.rs:524); the worker exits at once and attempt_run writes interrupted.json
AttemptConnectFails ==
  /\ pc = "attempt" /\ brokerDown
  /\ IF ConnectErrorCounted
       THEN runs' = [runs EXCEPT ![seq].fails = @ + 1] /\ pc' = "failed" /\ UNCHANGED exitCode
       ELSE Exit(1) /\ UNCHANGED runs
  /\ UNCHANGED <<stalled, filingFailures, pause, beads, seq, ran, logged, trackerBroken, brokerDown, budget>>

\* sweep.rs:1106-1132: give up at MAX_FAILED_ATTEMPTS, otherwise go round again
AfterFailure ==
  /\ pc = "failed"
  /\ IF runs[seq].fails >= MaxFailed
       THEN GiveUp(seq) /\ seq' = seq + 1 /\ ran' = ran + 1
       ELSE UNCHANGED <<runs, seq, ran, brokerDown>>
  /\ pc' = "head"
  /\ UNCHANGED <<stalled, filingFailures, pause, beads, exitCode, logged, trackerBroken, budget, brokerDown>>

\* run.sh: echo "$(date -Is) sweep pass end exit $?" then sleep 60
Echo ==
  /\ pc = "exited"
  /\ logged' = IF EchoResetsStatus THEN 0 ELSE exitCode
  /\ pc' = "idle"
  /\ UNCHANGED <<runs, stalled, filingFailures, pause, beads, seq, ran, exitCode, trackerBroken, budget, brokerDown>>

\* environment: the pass is killed anywhere (reboot, kill); nothing in memory survives
Kill ==
  /\ pc \in {"head", "file", "mark", "limit", "pick", "attempt", "failed"}
  /\ budget.kills > 0 /\ budget' = [budget EXCEPT !.kills = @ - 1]
  /\ Exit(1)
  /\ UNCHANGED <<runs, stalled, filingFailures, pause, beads, seq, ran, logged, trackerBroken, brokerDown>>

BreakTracker ==
  /\ ~trackerBroken /\ budget.breaks > 0
  /\ trackerBroken' = TRUE /\ budget' = [budget EXCEPT !.breaks = @ - 1]
  /\ UNCHANGED <<runs, stalled, filingFailures, pause, beads, pc, seq, ran, exitCode, logged, brokerDown>>

\* the owner fixes the tracker clone, and (a separate step) deletes STALLED
OwnerFixesTracker ==
  /\ trackerBroken /\ trackerBroken' = FALSE
  /\ UNCHANGED <<runs, stalled, filingFailures, pause, beads, pc, seq, ran, exitCode, logged, budget, brokerDown>>

OwnerDeletesStalled ==
  /\ stalled /\ stalled' = FALSE
  /\ UNCHANGED <<runs, filingFailures, pause, beads, pc, seq, ran, exitCode, logged, trackerBroken, budget, brokerDown>>

BrokerGoesDown ==
  /\ ~brokerDown /\ budget.outages > 0
  /\ brokerDown' = TRUE /\ budget' = [budget EXCEPT !.outages = @ - 1]
  /\ UNCHANGED <<runs, stalled, filingFailures, pause, beads, pc, seq, ran, exitCode, logged, trackerBroken>>

BrokerComesUp ==
  /\ brokerDown /\ brokerDown' = FALSE
  /\ UNCHANGED <<runs, stalled, filingFailures, pause, beads, pc, seq, ran, exitCode, logged, trackerBroken, budget>>

OwnerPause ==
  /\ ~pause /\ budget.pauses > 0
  /\ pause' = TRUE /\ budget' = [budget EXCEPT !.pauses = @ - 1]
  /\ UNCHANGED <<runs, stalled, filingFailures, beads, pc, seq, ran, exitCode, logged, trackerBroken, brokerDown>>

OwnerResume ==
  /\ pause /\ pause' = FALSE
  /\ UNCHANGED <<runs, stalled, filingFailures, beads, pc, seq, ran, exitCode, logged, trackerBroken, budget, brokerDown>>

PassStep == StartPass \/ Head \/ File \/ Mark \/ Limit \/ Pick \/ AttemptOk \/ AttemptFails
            \/ AttemptConnectFails \/ AfterFailure \/ Echo
Next == PassStep \/ AttemptTransient \/ Kill \/ BreakTracker \/ OwnerFixesTracker
        \/ OwnerDeletesStalled \/ OwnerPause \/ OwnerResume \/ BrokerGoesDown \/ BrokerComesUp

Fairness == /\ WF_vars(StartPass) /\ WF_vars(Head) /\ WF_vars(File) /\ WF_vars(Mark)
            /\ WF_vars(Limit) /\ WF_vars(Pick) /\ WF_vars(AttemptOk \/ AttemptFails)
            /\ WF_vars(AfterFailure) /\ WF_vars(Echo) /\ WF_vars(AttemptConnectFails)
            /\ WF_vars(OwnerFixesTracker) /\ WF_vars(OwnerDeletesStalled) /\ WF_vars(OwnerResume)
            /\ WF_vars(BrokerComesUp)
Spec == Init /\ [][Next]_vars /\ Fairness
\* for the seen-to-fail liveness check: an owner who never deletes STALLED
FairnessNoOwner == /\ WF_vars(StartPass) /\ WF_vars(Head) /\ WF_vars(File) /\ WF_vars(Mark)
                   /\ WF_vars(Limit) /\ WF_vars(Pick) /\ WF_vars(AttemptOk \/ AttemptFails)
                   /\ WF_vars(AfterFailure) /\ WF_vars(Echo) /\ WF_vars(AttemptConnectFails)
                   /\ WF_vars(OwnerFixesTracker) /\ WF_vars(OwnerResume) /\ WF_vars(BrokerComesUp)
SpecNoOwner == Init /\ [][Next]_vars /\ FairnessNoOwner

--------------------------------------------------------------------------
Visited(f) == LastOf(f) # 0
ClosedRunsOf(f) == {n \in Seqs : runs[n].fn = f /\ Closed(n)}

\* P1 (harness): execute() never returns Ok while STALLED exists.
HarnessNeverSucceedsWhileStalled == (pc = "exited" /\ exitCode = 0) => ~stalled
\* P1 (run.sh): the "sweep pass end exit 0" line is written only for a pass that exited 0.
LogNeverReportsSuccessForFailedPass == (logged = 0) => (exitCode = 0)
LogNeverReportsSuccessWhileStalled == (logged = 0) => ~stalled
\* P2: a cluster is filed as a bead at most once, across failures and kills.
ClusterFiledAtMostOnce == \A n \in Seqs : beads[n] <= 1
\* P3: nobody is swept twice before everybody was swept (or given up) once.
RoundRobin == \A f, g \in Fns : Cardinality(ClosedRunsOf(f)) >= 2 => Visited(g)
\* P4: a run is given up only after MaxFailed counted failures, and a backed-off
\*     function is not started again before its retry sequence.
GiveUpRule == \A n \in Seqs : runs[n].st = "gaveup" => runs[n].fails >= MaxFailed
\* P4b: the failures that give a function up are its own, not the infrastructure's
\*      (what is_transient_infra_error, sweep.rs:232, is there for).
GiveUpOnlyOnOwnFailures == \A n \in Seqs : runs[n].st = "gaveup" => runs[n].own >= MaxFailed
BackoffRespected ==
  \A m, n \in Seqs : (m < n /\ runs[m].st = "gaveup" /\ runs[n].fn = runs[m].fn) => n >= runs[m].until
\* P5 (liveness): with bounded outside trouble, every function is swept or given up,
\*     and every finished run is filed.
EveryFunctionVisited == <>(\A f \in Fns : Visited(f))
EveryDoneRunFiled == \A n \in Seqs : (runs[n].st = "done") ~> runs[n].filed
==========================================================================
