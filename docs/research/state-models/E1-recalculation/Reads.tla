-------------------------------- MODULE Reads --------------------------------
(* "Every formula whose precedents changed is calculated once and reads final   *)
(* values": a producer P (reads an input) and a reader R of P's cell, in one     *)
(* recalculation.  crates/calc-engine/src/recalc.rs: a read of a formula still   *)
(* to be evaluated waits (`apply` Attempt::Waits 2343, `defer` 4927); `stage`    *)
(* rewaves the readers the published index knows (5279-5310); the read's stamp   *)
(* holds the producer's requirement and the pass that computed its value         *)
(* (contract.rs `span_versions_at` 1021-1060); `queue_certificate_repairs`       *)
(* (5583) evaluates again what no longer matches; `next_wave` opens a new pass.  *)
EXTENDS Naturals

CONSTANTS
  Unstable,     \* TRUE: P's result can differ between two evaluations of one recalculation
                \* (a volatile user function; then its size changes and it is evaluated again)
  RIndexed,     \* TRUE: R's read is in the published reverse index (a placed reference, or a
                \* dynamic read an earlier recalculation published)
  MaxWaves,
  WaitRule,     \* TRUE: the code, a read of a formula still to be evaluated waits
  Repair,       \* TRUE: the code, queue_certificate_repairs before the work can finish
  CapWaves      \* TRUE: the code, past MAX_WAVES no further wave is opened (recalc.rs:4781)

VARIABLES
  sched, done,  \* admitted formulas, and those evaluated in the current wave
  pass,         \* the pass ordinal (a wave opens a new one)
  pVal, pPass,  \* P's staged value (0: none) and the pass that computed it
  rVal, rSaw,   \* R's staged value (what it read of P) and the version its stamp holds
  rewave, waves,
  evals,        \* ghost: formula -> results staged for it in this recalculation
  finished

vars == <<sched, done, pass, pVal, pPass, rVal, rSaw, rewave, waves, evals, finished>>
Old == 100          \* the published value of P before this recalculation, and its version

Init ==
  /\ sched \in {{"P"}, {"P", "R"}, {"R"}}        \* what the edit made dirty
  /\ done = {} /\ pass = 1 /\ pVal = 0 /\ pPass = 0 /\ rVal = 0 /\ rSaw = 0
  /\ rewave = {} /\ waves = 0 /\ evals = [n \in {"P", "R"} |-> 0] /\ finished = FALSE

\* the version of P a read sees now: the pass of its staged value, 0 while P is admitted and
\* not evaluated, the published version when this recalculation does not calculate P
PVersion == IF "P" \in done THEN pPass ELSE IF "P" \in sched THEN 0 ELSE Old
PValue == IF "P" \in done THEN pVal ELSE Old

EvalP ==
  /\ ~finished /\ "P" \in sched /\ "P" \notin done
  /\ \E v \in (IF Unstable THEN {pass, pass + 10} ELSE {1}) :
       /\ pVal' = v /\ pPass' = pass
       \* its filled area changed: the readers the index knows, and itself (sizing)
       /\ rewave' = rewave \cup (IF pVal # 0 /\ v # pVal /\ RIndexed /\ ("R" \in done \/ "R" \notin sched)
                                   THEN {"R"} ELSE {})
                           \cup (IF Unstable /\ v # pVal /\ (~CapWaves \/ waves < MaxWaves) THEN {"P"} ELSE {})
  \* (without the cap the counters stop, to keep the mutated model finite)
  /\ done' = done \cup {"P"} /\ evals' = [evals EXCEPT !["P"] = IF ~CapWaves /\ @ >= 3 THEN @ ELSE @ + 1]
  /\ UNCHANGED <<sched, pass, rVal, rSaw, waves, finished>>

EvalR ==
  /\ ~finished /\ "R" \in sched /\ "R" \notin done
  /\ WaitRule => ~("P" \in sched /\ "P" \notin done)
  /\ rVal' = PValue /\ rSaw' = PVersion
  /\ done' = done \cup {"R"} /\ evals' = [evals EXCEPT !["R"] = IF ~CapWaves /\ @ >= 3 THEN @ ELSE @ + 1]
  /\ UNCHANGED <<sched, pass, pVal, pPass, rewave, waves, finished>>

RStale == "R" \in done /\ rSaw # PVersion
AllDone == sched \subseteq done

NextWave ==
  /\ ~finished /\ AllDone
  /\ LET roots == rewave \cup (IF Repair /\ RStale THEN {"R"} ELSE {}) IN
     /\ roots # {}
     /\ sched' = sched \cup roots /\ done' = done \ roots
  /\ rewave' = {}
  /\ waves' = IF ~CapWaves /\ waves >= MaxWaves THEN waves ELSE waves + 1
  /\ pass' = IF ~CapWaves /\ waves >= MaxWaves THEN pass ELSE pass + 1
  /\ UNCHANGED <<pVal, pPass, rVal, rSaw, evals, finished>>

Finish ==
  /\ ~finished /\ AllDone /\ rewave = {} /\ (Repair => ~RStale)
  /\ finished' = TRUE
  /\ UNCHANGED <<sched, done, pass, pVal, pPass, rVal, rSaw, rewave, waves, evals>>

Next == EvalP \/ EvalR \/ NextWave \/ Finish
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)

--------------------------------------------------------------------------
\* P1: what is published was computed from final values.
ReadsAreFinal == (finished /\ "R" \in sched) => rVal = PValue
\* P2: with stable results every admitted formula is evaluated to a result exactly once.
EvaluatedOnce == finished => \A n \in sched : evals[n] = 1
\* P3 (liveness): the recalculation finishes.
Finishes == <>finished
==========================================================================
