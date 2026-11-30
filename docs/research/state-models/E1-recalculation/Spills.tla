------------------------------- MODULE Spills -------------------------------
(* Spill placement within one recalculation and across its publication:          *)
(* crates/calc-engine/src/recalc.rs `collision` (6790-6861), `array_outcome`     *)
(* (6714), `stage` (5145-5317: staged spills, sizing 5203-5253, readers of a     *)
(* changed area 5279-5310), `next_wave` (4763), `queue_certificate_repairs`      *)
(* (5583), the SpillReservation proof (6002-6014) and its check (contract.rs     *)
(* 1458-1486), `finish` (3068-3118).  Two dynamic-array formulas whose larger    *)
(* results want a common cell.                                                   *)
EXTENDS Naturals, FiniteSets

CONSTANTS
  Anchors,       \* dynamic-array formulas
  Sizing,        \* anchors whose result size can differ between two evaluations of one
                 \* recalculation (a volatile user function, P04)
  Cells,         \* cells beside the anchors
  Common,        \* the cells every anchor's large result fills (its small result fills none)
  MaxWaves, MaxSizeChanges, MaxRecalcs,
  SeeStagedSpills,      \* TRUE: the code, collision() looks at the staged spills (recalc.rs:6812-6819)
  ReservationSeesStaged, \* FALSE: the code, a SpillReservation proof is checked against
                        \* published versions only. TRUE: repair in the model
  RewaveBlocked         \* FALSE: the code at aecb8559e.  TRUE: the code since a8e7a4eba (the fix of
                        \* dc-wlu0u): stage() also schedules the formulas of work.blocked_spills
                        \* whose extent meets the changed footprint

VARIABLES
  authored,   \* cells of Common that hold an input
  pub,        \* anchor -> "none" | "scalar" | "fills" | "blocked": what the grid shows
  indexed,    \* anchor -> its extent is filed in the reverse index (set_dynamic at publish)
  phase,      \* "idle" | "calc"
  sched, done, \* this recalculation: admitted anchors, and those evaluated in the current wave
  st,         \* anchor -> staged outcome, same values as pub ("none": nothing staged)
  filled,     \* anchor -> it has a staged filled area (work.filled is Some(Some(_)))
  want,       \* anchor -> "small" | "large": the size its next evaluation returns
  rewave, waves, sizeChanges, recalcs

vars == <<authored, pub, indexed, phase, sched, done, st, filled, want, rewave, waves, sizeChanges, recalcs>>

Out == {"none", "scalar", "fills", "blocked"}
TypeOK ==
  /\ authored \subseteq Common /\ pub \in [Anchors -> Out] /\ st \in [Anchors -> Out]
  /\ indexed \in [Anchors -> BOOLEAN] /\ filled \in [Anchors -> BOOLEAN]
  /\ phase \in {"idle", "calc"} /\ sched \subseteq Anchors /\ done \subseteq Anchors
  /\ want \in [Anchors -> {"small", "large"}] /\ rewave \subseteq Anchors
  /\ waves \in 0..(MaxWaves + 1) /\ sizeChanges \in 0..MaxSizeChanges /\ recalcs \in 0..MaxRecalcs

Init ==
  /\ authored = {} /\ pub = [a \in Anchors |-> "none"] /\ indexed = [a \in Anchors |-> FALSE]
  /\ phase = "idle" /\ sched = {} /\ done = {} /\ st = [a \in Anchors |-> "none"]
  /\ filled = [a \in Anchors |-> FALSE] /\ want \in [Anchors -> {"small", "large"}]
  /\ rewave = {} /\ waves = 0 /\ sizeChanges = 0 /\ recalcs = 0

\* an input typed into, or cleared from, a cell both large results want; its readers by the
\* published index become dirty (edit.rs: seeds and their dirty closure)
Edit(c) ==
  /\ phase = "idle" /\ recalcs < MaxRecalcs /\ c \in Common
  /\ authored' = IF c \in authored THEN authored \ {c} ELSE authored \cup {c}
  /\ sched' = {a \in Anchors : indexed[a]} \cup Sizing /\ phase' = "calc" /\ recalcs' = recalcs + 1
  /\ done' = {} /\ st' = [a \in Anchors |-> "none"] /\ filled' = [a \in Anchors |-> FALSE]
  /\ rewave' = {} /\ waves' = 0
  /\ UNCHANGED <<pub, indexed, want, sizeChanges>>

\* formulas entered (or a full calculation asked for): they are admitted, with the volatile ones
Enter(S) ==
  /\ phase = "idle" /\ recalcs < MaxRecalcs /\ S # {}
  /\ sched' = S \cup Sizing /\ phase' = "calc" /\ recalcs' = recalcs + 1
  /\ done' = {} /\ st' = [a \in Anchors |-> "none"] /\ filled' = [a \in Anchors |-> FALSE]
  /\ rewave' = {} /\ waves' = 0
  /\ UNCHANGED <<authored, pub, indexed, want, sizeChanges>>

\* collision(): an input, another anchor's staged spill, or the published spill of an anchor
\* this recalculation does not calculate, blocks; one it has still to evaluate makes it wait
StagedFills(b) == b \in done /\ st[b] = "fills"
MustWait(a) == \E b \in Anchors \ {a} : pub[b] = "fills" /\ b \in sched /\ b \notin done /\ st[b] = "none"
Blocked(a) ==
  \/ authored # {}
  \/ (SeeStagedSpills /\ \E b \in Anchors \ {a} : StagedFills(b))
  \/ \E b \in Anchors \ {a} : pub[b] = "fills" /\ b \notin sched

\* the readers stage() finds for a changed area: only what the published index knows
IndexReaders(a) == {b \in Anchors \ {a} : indexed[b]}

Eval(a) ==
  /\ phase = "calc" /\ a \in sched /\ a \notin done
  /\ want[a] = "large" => ~MustWait(a)
  /\ LET out == IF want[a] = "small" THEN "scalar" ELSE IF Blocked(a) THEN "blocked" ELSE "fills"
         before == IF st[a] # "none" \/ filled[a] THEN filled[a] ELSE pub[a] = "fills"
         after == out = "fills"
         \* every large result wants Common, so a blocked formula's extent meets any footprint
         blockedBy == IF RewaveBlocked THEN {b \in Anchors \ {a} : st[b] = "blocked"} ELSE {}
         readers == IF before # after
                      THEN {b \in IndexReaders(a) \cup blockedBy : b \in done \/ b \notin sched} ELSE {}
         \* sizing (recalc.rs:5203-5253): a volatile spill whose size changed is evaluated again
         again == IF a \in Sizing /\ out # "blocked" /\ before # after THEN {a} ELSE {} IN
     /\ st' = [st EXCEPT ![a] = out] /\ filled' = [filled EXCEPT ![a] = after]
     /\ rewave' = rewave \cup readers \cup again
  /\ done' = done \cup {a}
  /\ UNCHANGED <<authored, pub, indexed, phase, sched, want, waves, sizeChanges, recalcs>>

\* the user function returns another size the next time it is called
SizeChanges(a) ==
  /\ a \in Sizing /\ sizeChanges < MaxSizeChanges /\ sizeChanges' = sizeChanges + 1
  /\ want' = [want EXCEPT ![a] = IF @ = "small" THEN "large" ELSE "small"]
  /\ UNCHANGED <<authored, pub, indexed, phase, sched, done, st, filled, rewave, waves, recalcs>>

\* the staged outcome of `a` no longer matches the staged state: what a reservation proof
\* that saw staged footprints would catch (queue_certificate_repairs)
Stale(a) == a \in done /\ ((st[a] = "blocked" /\ ~Blocked(a)) \/ (st[a] = "fills" /\ Blocked(a)))
AllDone == sched \subseteq done

\* next_wave: the roots and their readers by the index are scheduled again; their staged
\* spills leave work.spills (recalc.rs:4809-4816)
NextWave ==
  /\ phase = "calc" /\ AllDone
  /\ LET repairs == IF ReservationSeesStaged THEN {a \in Anchors : Stale(a)} ELSE {}
         roots == rewave \cup repairs
         wave == roots \cup UNION {IndexReaders(a) : a \in roots} IN
     /\ roots # {} /\ waves < MaxWaves
     /\ sched' = sched \cup wave /\ done' = done \ wave
     /\ st' = [a \in Anchors |-> IF a \in wave THEN "none" ELSE st[a]]
     /\ rewave' = {} /\ waves' = waves + 1
  /\ UNCHANGED <<authored, pub, indexed, phase, filled, want, sizeChanges, recalcs>>

\* finish(): every staged result and spill is installed, its extent filed in the index
Finish ==
  /\ phase = "calc" /\ AllDone /\ rewave = {}
  /\ ReservationSeesStaged => \A a \in Anchors : ~Stale(a)
  /\ pub' = [a \in Anchors |-> IF a \in sched THEN st[a] ELSE pub[a]]
  /\ indexed' = [a \in Anchors |-> IF a \in sched THEN st[a] \in {"fills", "blocked"} ELSE indexed[a]]
  /\ phase' = "idle" /\ sched' = {} /\ done' = {}
  /\ UNCHANGED <<authored, st, filled, want, rewave, waves, sizeChanges, recalcs>>

Next == \/ \E c \in Common : Edit(c)
        \/ \E S \in SUBSET Anchors : Enter(S)
        \/ \E a \in Anchors : Eval(a) \/ SizeChanges(a)
        \/ NextWave \/ Finish
Spec == Init /\ [][Next]_vars

--------------------------------------------------------------------------
Shows(a) == phase = "idle" /\ pub[a]
\* P1: no cell is filled by two spills, and a spill never covers a cell that holds an input.
NoOverlap ==
  phase = "idle" => /\ Cardinality({a \in Anchors : pub[a] = "fills"}) <= 1
                    /\ (authored # {} => \A a \in Anchors : pub[a] # "fills")
\* P2: a formula shows #SPILL! only while something is in its way.
SpillErrorHasACause ==
  phase = "idle" => \A a \in Anchors :
    pub[a] = "blocked" => (authored # {} \/ \E b \in Anchors \ {a} : pub[b] = "fills")
==========================================================================
