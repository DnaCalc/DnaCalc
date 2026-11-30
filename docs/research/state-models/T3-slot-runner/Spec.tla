---------------------------- MODULE Spec ----------------------------
(* The firehorse slot runner: ~/codex-runs/slots/runner.sh (30 lines), one       *)
(* process per slot, with each lane's launch.sh, its start file and the review.  *)
EXTENDS Naturals, FiniteSets

CONSTANTS
  NLanes,       \* lanes in the slot list, in list order 1..NLanes
  Unseen,       \* lanes whose agent pid_of() cannot find (its pgrep pattern or stream name misses)
  Looped,       \* lanes started through a loop (lloop.sh): the agent is run again after 20 s
  MaxRuns,      \* runs of a looped lane
  MaxPullFails, \* budget: launch.sh exits before writing `start` (cd or git pull failed)
  InOrder,      \* assumption: the coordinator writes launch.sh files in list order,
                \* and not in the instant the runner is half way down the list
  CheckStart    \* TRUE: the code, a lane with a start file is not launched. FALSE: mutation

Lanes == 1..NLanes
VARIABLES
  pc,        \* runner: "scan" | "wait" | "slept"
  i,         \* runner: position in the list (NLanes + 1: past the end)
  watch,     \* runner: the pid it waits for in `while kill -0 $P`
  launcher,  \* lane -> launch.sh exists and is executable (the coordinator writes it)
  started,   \* lane -> the start file exists
  agent,     \* lane -> pid of its live agent process, 0 if none
  runsLeft,  \* lane -> runs its loop will still start
  starts,    \* lane -> times the runner's launch started an agent
  reviews,   \* lane -> times a review was started
  early,     \* ghost: a review was started while the lane still had work to run
  nextPid, pullFails

vars == <<pc, i, watch, launcher, started, agent, runsLeft, starts, reviews, early, nextPid, pullFails>>
MaxPid == NLanes * MaxRuns + 1

TypeOK ==
  /\ pc \in {"scan", "wait", "slept"} /\ i \in 1..(NLanes + 1) /\ watch \in 0..MaxPid
  /\ launcher \in [Lanes -> BOOLEAN] /\ started \in [Lanes -> BOOLEAN]
  /\ agent \in [Lanes -> 0..MaxPid] /\ runsLeft \in [Lanes -> 0..MaxRuns]
  /\ starts \in [Lanes -> 0..2] /\ reviews \in [Lanes -> 0..2]
  /\ early \in BOOLEAN /\ nextPid \in 1..(MaxPid + 1) /\ pullFails \in 0..MaxPullFails

Init ==
  /\ pc = "scan" /\ i = 1 /\ watch = 0
  /\ launcher = [l \in Lanes |-> FALSE] /\ started = [l \in Lanes |-> FALSE]
  /\ agent = [l \in Lanes |-> 0] /\ runsLeft = [l \in Lanes |-> 0]
  /\ starts = [l \in Lanes |-> 0] /\ reviews = [l \in Lanes |-> 0]
  /\ early = FALSE /\ nextPid = 1 /\ pullFails = MaxPullFails

Live(l) == agent[l] # 0 \/ runsLeft[l] > 0       \* the lane's agent or its loop is still going
\* pid_of (runner.sh:8): a claude/agy process whose stdout is the lane's stream.jsonl
PidOf(l) == IF l \in Unseen THEN 0 ELSE agent[l]
\* review (runner.sh:9-14): nothing if review-argon.md exists, else a background agy
Review(l) ==
  /\ reviews' = [reviews EXCEPT ![l] = IF reviews[l] = 0 THEN 1 ELSE reviews[l]]
  /\ early' = (early \/ (reviews[l] = 0 /\ Live(l)))

\* the coordinator makes a lane's launch.sh
WriteLauncher(l) ==
  /\ ~launcher[l]
  /\ InOrder => (\A k \in 1..(l - 1) : launcher[k]) /\ (pc # "scan" \/ i = 1 \/ i = NLanes + 1)
  /\ launcher' = [launcher EXCEPT ![l] = TRUE]
  /\ UNCHANGED <<pc, i, watch, started, agent, runsLeft, starts, reviews, early, nextPid, pullFails>>

\* runner.sh:19-22: a started lane; wait for its process if pid_of finds one
ScanStarted ==
  /\ pc = "scan" /\ i <= NLanes /\ started[i] /\ CheckStart
  /\ IF PidOf(i) # 0 THEN pc' = "wait" /\ watch' = PidOf(i) /\ UNCHANGED i
                     ELSE i' = i + 1 /\ UNCHANGED <<pc, watch>>
  /\ UNCHANGED <<launcher, started, agent, runsLeft, starts, reviews, early, nextPid, pullFails>>

\* runner.sh:21: the watched pid is gone; "ended", review, continue
WaitOver ==
  /\ pc = "wait" /\ agent[i] # watch
  /\ Review(i)
  /\ pc' = "scan" /\ i' = i + 1 /\ watch' = 0
  /\ UNCHANGED <<launcher, started, agent, runsLeft, starts, nextPid, pullFails>>

\* runner.sh:24: no launch.sh yet
ScanNoLauncher ==
  /\ pc = "scan" /\ i <= NLanes /\ (~started[i] \/ ~CheckStart) /\ ~launcher[i]
  /\ i' = i + 1
  /\ UNCHANGED <<pc, watch, launcher, started, agent, runsLeft, starts, reviews, early, nextPid, pullFails>>

\* runner.sh:25-26 and launch.sh: write start, start the agent in the background; sleep 30; break
Launch ==
  /\ pc = "scan" /\ i <= NLanes /\ (~started[i] \/ ~CheckStart) /\ launcher[i]
  /\ \/ /\ started' = [started EXCEPT ![i] = TRUE]
        /\ agent' = [agent EXCEPT ![i] = nextPid] /\ nextPid' = nextPid + 1
        /\ runsLeft' = [runsLeft EXCEPT ![i] = IF i \in Looped THEN MaxRuns - 1 ELSE 0]
        /\ starts' = [starts EXCEPT ![i] = IF @ < 2 THEN @ + 1 ELSE @]
        /\ UNCHANGED pullFails
     \/ /\ pullFails > 0 /\ pullFails' = pullFails - 1       \* `git pull || exit 1` before `date > start`
        /\ UNCHANGED <<started, agent, runsLeft, starts, nextPid>>
  /\ pc' = "slept"
  /\ UNCHANGED <<i, watch, launcher, reviews, early>>

\* runner.sh:26-28: after `sleep 30` (a launch) or `sleep 120` (nothing started) the list is read again
Rescan ==
  /\ \/ pc = "slept" \/ (pc = "scan" /\ i = NLanes + 1)
  /\ pc' = "scan" /\ i' = 1
  /\ UNCHANGED <<watch, launcher, started, agent, runsLeft, starts, reviews, early, nextPid, pullFails>>

\* the agent process ends (done, timeout 7200, or a failure within seconds)
AgentEnds(l) ==
  /\ agent[l] # 0 /\ agent' = [agent EXCEPT ![l] = 0]
  /\ UNCHANGED <<pc, i, watch, launcher, started, runsLeft, starts, reviews, early, nextPid, pullFails>>
\* lloop.sh:17-19: after `sleep 20` the loop runs the agent again
LoopRuns(l) ==
  /\ agent[l] = 0 /\ runsLeft[l] > 0
  /\ agent' = [agent EXCEPT ![l] = nextPid] /\ nextPid' = nextPid + 1
  /\ runsLeft' = [runsLeft EXCEPT ![l] = @ - 1]
  /\ UNCHANGED <<pc, i, watch, launcher, started, starts, reviews, early, pullFails>>

Next == \/ ScanStarted \/ WaitOver \/ ScanNoLauncher \/ Launch \/ Rescan
        \/ \E l \in Lanes : WriteLauncher(l) \/ AgentEnds(l) \/ LoopRuns(l)
Spec == /\ Init /\ [][Next]_vars
        /\ WF_vars(ScanStarted) /\ WF_vars(WaitOver) /\ WF_vars(ScanNoLauncher) /\ WF_vars(Launch)
        /\ WF_vars(Rescan) /\ \A l \in Lanes : WF_vars(AgentEnds(l)) /\ WF_vars(LoopRuns(l))
                                              /\ SF_vars(WriteLauncher(l))

--------------------------------------------------------------------------
\* P1: each queued lane starts at most once.
StartsAtMostOnce == \A l \in Lanes : starts[l] <= 1
\* P2: the next lane starts only after the previous one ended (one live lane per slot).
OneLaneAtATime == Cardinality({l \in Lanes : Live(l)}) <= 1
\* P3: a review never runs twice.
ReviewAtMostOnce == \A l \in Lanes : reviews[l] <= 1
\* P4: the review is of finished work.
ReviewAfterTheLaneEnded == ~early
\* P5 (liveness): every lane is started, and every lane that ended is reviewed.
EveryLaneStarts == \A l \in Lanes : <>started[l]
EveryEndedLaneReviewed == \A l \in Lanes : <>[](started[l] /\ ~Live(l)) => <>(reviews[l] = 1)
==========================================================================
