---------------------------------- MODULE Rtd ----------------------------------
(* The RTD admission ledger for one topic: crates/calc-fml/src/rtd.rs `admit`    *)
(* (106-171), a pure function from a ledger and an event to the next ledger and  *)
(* a verdict; calc-host recalc.rs `update_rtd` (544) and `retire_rtd` (589) call *)
(* it.  "Each topic holds the entry of its latest connection incarnation; a      *)
(* lease above the held one replaces it and starts a new sequence, and retiring  *)
(* an old lease keeps the newer entry.  A lease is never recycled: retiring      *)
(* keeps a tombstone."                                                           *)
EXTENDS Naturals

CONSTANTS
  Leases,          \* connection incarnations, numbered as they are issued
  MaxSeq,
  MaxEvents,
  OneLiveLease,    \* TRUE: the owners, a topic has one live lease: a new one is issued only after
                   \* the one before it was retired (calc-com-host rtd.rs: `by_key`, one topic one
                   \* lease; `begin_replacement` 217-270 retires the logical lease and drops its
                   \* queued updates before the replacement connects)
  CheckTombstone,  \* TRUE: the code, an update of a retired lease is refused (rtd.rs:117-120)
  CheckSequence,   \* TRUE: the code, an update at or below the held sequence is refused (rtd.rs:124-135)
  RememberHighest  \* FALSE: the code, the ledger knows a topic's incarnation only while it
                   \* holds its entry. TRUE: the highest admitted incarnation is kept

VARIABLES
  held,      \* the topic's entry: [lease, seq], or [lease |-> 0, seq |-> 0] for none
  retired,   \* tombstones
  version,   \* the ledger's view version
  highest,   \* ghost (and, with RememberHighest, state): the highest incarnation admitted
  events,
  wentBack,     \* ghost: an update of an older incarnation was admitted after a newer one
  admittedDead, \* ghost: an update of a retired incarnation was admitted
  seqBack       \* ghost: an update at or below the held sequence of its incarnation was admitted

vars == <<held, retired, version, highest, events, wentBack, admittedDead, seqBack>>
NoEntry == [lease |-> 0, seq |-> 0]

Init == /\ held = NoEntry /\ retired = {} /\ version = 0 /\ highest = 0 /\ events = 0
        /\ wentBack = FALSE /\ admittedDead = FALSE /\ seqBack = FALSE

\* RtdEvent::Update: InvalidValue, Retired, StaleSequence, Duplicate or Accepted
Update(l, s) ==
  /\ events < MaxEvents /\ events' = events + 1
  /\ OneLiveLease => (\A k \in Leases : k < l => k \in retired)
  /\ IF \/ (CheckTombstone /\ l \in retired)
        \/ (held # NoEntry /\ (l < held.lease \/ (CheckSequence /\ l = held.lease /\ s <= held.seq)))
        \/ (RememberHighest /\ l < highest)
       THEN UNCHANGED <<held, version, highest, wentBack, admittedDead, seqBack>>
       ELSE /\ held' = [lease |-> l, seq |-> s] /\ version' = version + 1
            /\ highest' = IF l > highest THEN l ELSE highest
            /\ wentBack' = (wentBack \/ l < highest)
            /\ admittedDead' = (admittedDead \/ l \in retired)
            /\ seqBack' = (seqBack \/ (held # NoEntry /\ l = held.lease /\ s <= held.seq))
  /\ UNCHANGED retired

\* RtdEvent::Retire: the incarnation's entry goes, a newer one's stays; a tombstone is kept
Retire(l) ==
  /\ events < MaxEvents /\ events' = events + 1
  /\ IF l \in retired THEN UNCHANGED <<held, retired, version>>
     ELSE /\ retired' = retired \cup {l} /\ version' = version + 1
          /\ held' = IF held.lease = l THEN NoEntry ELSE held
  /\ UNCHANGED <<highest, wentBack, admittedDead, seqBack>>

Next == \E l \in Leases : Retire(l) \/ \E s \in 1..MaxSeq : Update(l, s)
Spec == Init /\ [][Next]_vars

--------------------------------------------------------------------------
\* P1: an update of a retired incarnation is never admitted.
RetiredStaysOut == ~admittedDead /\ held.lease \notin retired
\* P2: the topic never goes back to an older incarnation.
IncarnationNeverGoesBack == ~wentBack
\* P3: within one incarnation the sequence only grows (the entry never holds an older one).
\* (First written as held.lease <= highest, which the ghost makes true whatever the ledger does.)
SequenceOnlyGrows == ~seqBack
==========================================================================
