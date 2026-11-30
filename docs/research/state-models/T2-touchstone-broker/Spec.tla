---------------------------- MODULE Spec ----------------------------
(* The Touchstone Excel broker: tools/excel-service/touchstone/broker.py and     *)
(* batcher.py.  One asyncio loop: each action is the code between two awaits.    *)
(* Every handler ends in kick(), so nothing else happens while kick can dispatch.*)
EXTENDS Naturals, FiniteSets

CONSTANTS
  N,             \* --workers: worker 3 is the serial one (WORKER_MT), the last other one is primary
  Reqs,          \* request ids
  TwoItemReqs,   \* requests whose piece has two items (two groups); the others have one
  IsolatedReqs,  \* requests calling a function in batcher.isolate (crashed Excel twice before)
  MaxCrashes, MaxLost, MaxXerr, MaxStartFails, MaxRecycles, MaxStalls,   \* environment budgets
  OneAtATime,    \* FALSE: the code. TRUE: repair, no suspect batch while another one is running
  DiscardOnFail, \* FALSE: the code. TRUE: repair, fail_batch also takes the piece's queued items out
  SkipFailed     \* TRUE: the code, respond() skips a failed piece (broker.py:1336). FALSE: mutation

VARIABLES
  phase,     \* worker -> "new" | "idle" | "run" | "rest" | "down"  (run, rest: Slot.state "busy")
  gen,       \* worker -> Slot.generation
  runs,      \* run_batch coroutines waiting for proc.run: [w, g, items, suspect]
  ist,       \* item -> "none" | "queued" | "flying" | "answered" | "dropped"
  sus,       \* item -> Item.suspect (or its function is isolated)
  pfail,     \* request -> Piece.fail is set
  inReqs,    \* request -> it is in Broker.requests
  poisoned,  \* request -> it is in Broker.poisoned (quarantined id)
  xerr,      \* request -> Request.excel_errors
  late,      \* ghost: an ANSWER frame was sent for a piece after its ERROR frame
  ranPoisoned, \* ghost: an item of a quarantined request was sent to Excel
  ranFailed,   \* ghost: an item was sent to Excel after its piece had failed
  budget

vars == <<phase, gen, runs, ist, sus, pfail, inReqs, poisoned, xerr, late, ranPoisoned, ranFailed, budget>>

Workers == 1..N
SerialW == IF N >= 3 THEN {3} ELSE {}
Plain == Workers \ SerialW
Max(S) == CHOOSE x \in S : \A y \in S : y <= x
Primary == IF Cardinality(Plain) > 1 THEN Max(Plain) ELSE 0     \* broker.py:380-385
Items == {<<r, k>> : r \in Reqs, k \in 1..2}
ItemsOf(r) == {<<r, k>> : k \in (IF r \in TwoItemReqs THEN 1..2 ELSE 1..1)}
Up == {"idle", "run", "rest"}                                   \* Slot.state in ("idle", "busy")

TypeOK ==
  /\ phase \in [Workers -> {"new", "idle", "run", "rest", "down"}]
  /\ gen \in [Workers -> 0..(MaxLost + MaxStalls)]
  /\ runs \subseteq [w : Workers, g : 0..(MaxLost + MaxStalls), items : SUBSET Items, suspect : BOOLEAN]
  /\ ist \in [Items -> {"none", "queued", "flying", "answered", "dropped"}]
  /\ sus \in [Items -> BOOLEAN]
  /\ pfail \in [Reqs -> BOOLEAN] /\ inReqs \in [Reqs -> BOOLEAN] /\ poisoned \in [Reqs -> BOOLEAN]
  /\ xerr \in [Reqs -> 0..2]
  /\ late \in BOOLEAN /\ ranPoisoned \in BOOLEAN /\ ranFailed \in BOOLEAN
  /\ budget \in [crashes : 0..MaxCrashes, lost : 0..MaxLost, xerr : 0..MaxXerr,
                 startFails : 0..MaxStartFails, recycles : 0..MaxRecycles, stalls : 0..MaxStalls]

Queued == {i \in Items : ist[i] = "queued"}
QSus == {i \in Queued : sus[i]}
QPlain == Queued \ QSus
Current(rb) == rb.g = gen[rb.w]
SuspectRunning == {rb.w : rb \in {x \in runs : x.suspect /\ Current(x)}}
PieceDone(r) == pfail[r] \/ \A i \in ItemsOf(r) : ist[i] = "answered"

\* isolation_slot() (broker.py:750-756): the primary while idle or busy, otherwise
\* min(available, key=(serial, state != "idle")), the first such worker in slot order
Less(w, v) ==
  LET sw == IF w \in SerialW THEN 1 ELSE 0   sv == IF v \in SerialW THEN 1 ELSE 0
      bw == IF phase[w] = "idle" THEN 0 ELSE 1   bv == IF phase[v] = "idle" THEN 0 ELSE 1 IN
  \/ sw < sv \/ (sw = sv /\ bw < bv) \/ (sw = sv /\ bw = bv /\ w < v)
IsoSlot ==
  IF Primary # 0 /\ phase[Primary] \in Up THEN Primary
  ELSE LET avail == {w \in Workers : phase[w] \in Up} IN
       IF avail = {} THEN Primary ELSE CHOOSE w \in avail : \A v \in avail \ {w} : Less(w, v)

\* one turn of kick()'s while loop (broker.py:673-701); take() gives the isolation worker
\* one suspect item alone, any worker a batch of the others (batcher.py:186-300)
SusAllowed == ~OneAtATime \/ SuspectRunning = {}
CanTake(c) == IF c = IsoSlot THEN (QSus # {} /\ SusAllowed) \/ QPlain # {} ELSE QPlain # {}
Cands == {c \in Workers : phase[c] = "idle" /\ CanTake(c)}
Before(c, d) == (c \notin SerialW /\ d \in SerialW) \/ ((c \in SerialW) = (d \in SerialW) /\ c < d)
KickCanDispatch == Cands # {}
\* kick(): "no worker without add-ins is up" -> fail_all (broker.py:684-687, 797)
KickCanFailAll == Queued # {} /\ \A w \in Workers : phase[w] = "down"
Quiet == ~KickCanDispatch /\ ~KickCanFailAll

Init ==
  /\ phase = [w \in Workers |-> "idle"] /\ gen = [w \in Workers |-> 0] /\ runs = {}
  /\ ist = [i \in Items |-> "none"] /\ sus = [i \in Items |-> FALSE]
  /\ pfail = [r \in Reqs |-> FALSE] /\ inReqs = [r \in Reqs |-> FALSE]
  /\ poisoned = [r \in Reqs |-> FALSE] /\ xerr = [r \in Reqs |-> 0]
  /\ late = FALSE /\ ranPoisoned = FALSE /\ ranFailed = FALSE
  /\ budget = [crashes |-> MaxCrashes, lost |-> MaxLost, xerr |-> MaxXerr,
               startFails |-> MaxStartFails, recycles |-> MaxRecycles, stalls |-> MaxStalls]

\* on_submit (broker.py:530-645): a poisoned id is refused; a new piece is queued; kick
Submit(r) ==
  /\ Quiet /\ ~inReqs[r] /\ ~poisoned[r] /\ \A i \in ItemsOf(r) : ist[i] = "none"
  /\ inReqs' = [inReqs EXCEPT ![r] = TRUE]
  /\ ist' = [i \in Items |-> IF i \in ItemsOf(r) THEN "queued" ELSE ist[i]]
  /\ sus' = [i \in Items |-> IF i \in ItemsOf(r) THEN r \in IsolatedReqs ELSE sus[i]]
  /\ UNCHANGED <<phase, gen, runs, pfail, poisoned, xerr, late, ranPoisoned, ranFailed, budget>>

Dispatch ==
  /\ KickCanDispatch
  /\ LET c == CHOOSE x \in Cands : \A y \in Cands \ {x} : Before(x, y) IN
     \E items \in (IF c = IsoSlot /\ SusAllowed THEN {{i} : i \in QSus} ELSE {}) \cup ((SUBSET QPlain) \ {{}}) :
       /\ runs' = runs \cup {[w |-> c, g |-> gen[c], items |-> items, suspect |-> items \subseteq QSus]}
       /\ ist' = [i \in Items |-> IF i \in items THEN "flying" ELSE ist[i]]
       /\ phase' = [phase EXCEPT ![c] = "run"]
       /\ ranPoisoned' = (ranPoisoned \/ \E i \in items : poisoned[i[1]])
       /\ ranFailed' = (ranFailed \/ \E i \in items : pfail[i[1]])
  /\ UNCHANGED <<gen, sus, pfail, inReqs, poisoned, xerr, late, budget>>

FailAll ==
  /\ KickCanFailAll
  /\ pfail' = [r \in Reqs |-> pfail[r] \/ \E i \in ItemsOf(r) : ist[i] = "queued"]
  /\ ist' = [i \in Items |-> IF ist[i] = "queued" THEN "dropped" ELSE ist[i]]
  /\ UNCHANGED <<phase, gen, runs, sus, inReqs, poisoned, xerr, late, ranPoisoned, ranFailed, budget>>

\* respond() (broker.py:1329-1366): an answer frame per item, unless its piece failed
Respond(items) ==
  /\ ist' = [i \in Items |-> IF i \in items /\ ~pfail[i[1]] THEN "answered"
                             ELSE IF i \in items THEN "dropped" ELSE ist[i]]
  /\ late' = (late \/ (~SkipFailed /\ \E i \in items : pfail[i[1]]))
\* fail_batch() (broker.py:1368-1383): every piece of the batch that is not done fails
FailBatch(items) ==
  /\ pfail' = [r \in Reqs |-> pfail[r] \/ ((\E i \in items : i[1] = r) /\ ~PieceDone(r))]
  /\ ist' = [i \in Items |-> IF i \in items THEN "dropped"
                             ELSE IF DiscardOnFail /\ ist[i] = "queued" /\ (\E j \in items : j[1] = i[1])
                               THEN "dropped" ELSE ist[i]]

\* run_batch: the worker answered (broker.py:944-960; replaced worker: 848-860)
RunOk(rb) ==
  /\ Quiet /\ rb \in runs
  /\ Respond(rb.items)
  /\ runs' = runs \ {rb}
  /\ phase' = IF Current(rb) THEN [phase EXCEPT ![rb.w] = "idle"] ELSE phase
  /\ UNCHANGED <<gen, sus, pfail, inReqs, poisoned, xerr, ranPoisoned, ranFailed, budget>>

\* Excel crashed (broker.py:897-911): one call alone is answered "excel-crashed"
\* (answer_crashed 1100); otherwise on_crash (1071) marks every item suspect and requeues it;
\* then finish_restart (1133): the slot stays busy while the worker restarts its Excel
RunCrash(rb) ==
  /\ Quiet /\ rb \in runs /\ budget.crashes > 0
  /\ budget' = [budget EXCEPT !.crashes = @ - 1]
  /\ runs' = runs \ {rb}
  /\ IF ~Current(rb)
       THEN FailBatch(rb.items) /\ UNCHANGED <<phase, sus, late>>
       ELSE /\ phase' = [phase EXCEPT ![rb.w] = "rest"]
            /\ IF Cardinality(rb.items) = 1
                 THEN Respond(rb.items) /\ UNCHANGED <<sus, pfail>>
                 ELSE /\ ist' = [i \in Items |-> IF i \in rb.items
                                    THEN (IF PieceDone(i[1]) THEN "dropped" ELSE "queued") ELSE ist[i]]
                      /\ sus' = [i \in Items |-> sus[i] \/ i \in rb.items]
                      /\ UNCHANGED <<pfail, late>>
  /\ UNCHANGED <<gen, inReqs, poisoned, xerr, ranPoisoned, ranFailed>>

\* excel-timeout or worker-lost (broker.py:931-943): fail_batch, then restart_slot (1152)
RunLost(rb) ==
  /\ Quiet /\ rb \in runs /\ budget.lost > 0
  /\ budget' = [budget EXCEPT !.lost = @ - 1]
  /\ runs' = runs \ {rb}
  /\ FailBatch(rb.items)
  /\ IF Current(rb)
       THEN gen' = [gen EXCEPT ![rb.w] = @ + 1] /\ phase' = [phase EXCEPT ![rb.w] = "new"]
       ELSE UNCHANGED <<gen, phase>>
  /\ UNCHANGED <<sus, inReqs, poisoned, xerr, late, ranPoisoned, ranFailed>>

\* excel-error on a batch of one request (broker.py:868-881): retry once, then
\* quarantine_request (1002-1056): poison the id, discard its queued items, fail its pieces
RunExcelError(rb) ==
  /\ Quiet /\ rb \in runs /\ budget.xerr > 0
  /\ budget' = [budget EXCEPT !.xerr = @ - 1]
  /\ LET owners == {i[1] : i \in rb.items} IN
     IF Current(rb) /\ Cardinality(owners) = 1 /\ (\A r \in owners : inReqs[r])
       THEN LET r == CHOOSE x \in owners : TRUE IN
            IF xerr[r] = 0
              THEN /\ xerr' = [xerr EXCEPT ![r] = 1]
                   /\ UNCHANGED <<runs, phase, ist, pfail, inReqs, poisoned>>
              ELSE /\ xerr' = [xerr EXCEPT ![r] = 2]
                   /\ poisoned' = [poisoned EXCEPT ![r] = TRUE]
                   /\ pfail' = [pfail EXCEPT ![r] = pfail[r] \/ ~PieceDone(r)]
                   /\ ist' = [i \in Items |-> IF i \in rb.items \/ (i[1] = r /\ ist[i] = "queued")
                                              THEN "dropped" ELSE ist[i]]
                   /\ inReqs' = [inReqs EXCEPT ![r] = FALSE]
                   /\ runs' = runs \ {rb}
                   /\ phase' = [phase EXCEPT ![rb.w] = "idle"]
       ELSE /\ FailBatch(rb.items)
            /\ runs' = runs \ {rb}
            /\ phase' = IF Current(rb) THEN [phase EXCEPT ![rb.w] = "idle"] ELSE phase
            /\ UNCHANGED <<inReqs, poisoned, xerr>>
  /\ UNCHANGED <<gen, sus, late, ranPoisoned, ranFailed>>

\* recycle_after_worker_event (broker.py:962-979): new hello, or kill and mark_down
RestartOk(w) == /\ Quiet /\ phase[w] = "rest" /\ phase' = [phase EXCEPT ![w] = "idle"]
                /\ UNCHANGED <<gen, runs, ist, sus, pfail, inReqs, poisoned, xerr, late, ranPoisoned, ranFailed, budget>>
\* start_slot (broker.py:394-407) after heal, restart_slot or recycle
StartOk(w) == /\ Quiet /\ phase[w] = "new" /\ phase' = [phase EXCEPT ![w] = "idle"]
              /\ UNCHANGED <<gen, runs, ist, sus, pfail, inReqs, poisoned, xerr, late, ranPoisoned, ranFailed, budget>>
StartFails(w) ==
  /\ Quiet /\ phase[w] \in {"new", "rest"} /\ budget.startFails > 0
  /\ budget' = [budget EXCEPT !.startFails = @ - 1]
  /\ phase' = [phase EXCEPT ![w] = "down"]                       \* mark_down (broker.py:419)
  /\ UNCHANGED <<gen, runs, ist, sus, pfail, inReqs, poisoned, xerr, late, ranPoisoned, ranFailed>>
\* heal() (broker.py:430-457): after the cool-down a down worker is started again
Heal(w) == /\ Quiet /\ phase[w] = "down" /\ phase' = [phase EXCEPT ![w] = "new"]
           /\ UNCHANGED <<gen, runs, ist, sus, pfail, inReqs, poisoned, xerr, late, ranPoisoned, ranFailed, budget>>
\* maybe_recycle (broker.py:758-772): an old idle worker, never the last one up, one at a time
Recycle(w) ==
  /\ Quiet /\ phase[w] = "idle" /\ budget.recycles > 0
  /\ Cardinality({v \in Workers : phase[v] \in Up}) > 1 /\ \A v \in Workers : phase[v] # "new"
  /\ budget' = [budget EXCEPT !.recycles = @ - 1]
  /\ phase' = [phase EXCEPT ![w] = "new"]
  /\ UNCHANGED <<gen, runs, ist, sus, pfail, inReqs, poisoned, xerr, late, ranPoisoned, ranFailed>>

\* heal_isolation_stall (broker.py:1586-1619): isolated calls that waited too long fail,
\* their requests are dropped, and the isolation worker is replaced (generation + 1)
StallHeal ==
  /\ Quiet /\ QSus # {} /\ budget.stalls > 0
  /\ budget' = [budget EXCEPT !.stalls = @ - 1]
  /\ LET stalled == {i[1] : i \in QSus} IN
     /\ pfail' = [r \in Reqs |-> pfail[r] \/ (r \in stalled /\ ~PieceDone(r))]
     /\ ist' = [i \in Items |-> IF i[1] \in stalled /\ ist[i] = "queued" THEN "dropped" ELSE ist[i]]
     /\ inReqs' = [r \in Reqs |-> inReqs[r] /\ r \notin stalled]
  /\ IF IsoSlot # 0 /\ phase[IsoSlot] \in Up
       THEN gen' = [gen EXCEPT ![IsoSlot] = @ + 1] /\ phase' = [phase EXCEPT ![IsoSlot] = "new"]
       ELSE UNCHANGED <<gen, phase>>
  /\ UNCHANGED <<runs, sus, poisoned, xerr, late, ranPoisoned, ranFailed>>

\* evict() (broker.py:1419-1432): the quarantine ends after POISON_SECONDS
PoisonExpires(r) == /\ Quiet /\ poisoned[r] /\ poisoned' = [poisoned EXCEPT ![r] = FALSE]
                    /\ UNCHANGED <<phase, gen, runs, ist, sus, pfail, inReqs, xerr, late, ranPoisoned, ranFailed, budget>>

RunEnds == \E rb \in runs : RunOk(rb) \/ RunCrash(rb) \/ RunLost(rb) \/ RunExcelError(rb)
Next == \/ \E r \in Reqs : Submit(r) \/ PoisonExpires(r)
        \/ Dispatch \/ FailAll \/ RunEnds \/ StallHeal
        \/ \E w \in Workers : RestartOk(w) \/ StartOk(w) \/ StartFails(w) \/ Heal(w) \/ Recycle(w)

Spec == /\ Init /\ [][Next]_vars
        /\ WF_vars(Dispatch) /\ WF_vars(FailAll) /\ WF_vars(RunEnds)
        /\ \A w \in Workers : WF_vars(RestartOk(w)) /\ WF_vars(StartOk(w)) /\ WF_vars(Heal(w))

--------------------------------------------------------------------------
\* P1 (README.md:103-105, broker.py:380, 751): suspect and isolated calls run on one worker.
OneIsolationWorker == Cardinality(SuspectRunning) <= 1
\* P2: after a piece's ERROR frame no ANSWER frame follows for it.
NoAnswerAfterFailure == ~late
\* P3: an item of a quarantined request is never sent to Excel.
QuarantinedNeverAsked == ~ranPoisoned
\* P3b: nothing is sent to Excel for a piece that has already failed (the intent of
\*      `if item.piece.done: continue` in on_crash, broker.py:1088, and of batcher.requeue).
FailedPieceNotRun == ~ranFailed
\* P4: a piece ends one way: every item answered, or failed; never both.
OneOutcome == \A r \in Reqs : ~(pfail[r] /\ \A i \in ItemsOf(r) : ist[i] = "answered")
\* P5 (liveness): no request waits forever.
NoRequestWaitsForever == \A r \in Reqs : inReqs[r] ~> (PieceDone(r) \/ ~inReqs[r])
==========================================================================
