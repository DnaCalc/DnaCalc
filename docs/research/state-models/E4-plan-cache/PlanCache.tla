---------------------------- MODULE PlanCache ----------------------------
(* CalcFml's plan interner and the owners of its plans:                          *)
(* crates/calc-fml/src/eval/mod.rs:867-950 (PlanCache: share, sweep_expired,     *)
(* evict_expired, derive(Clone)), closure.rs (a Closure owns its plan) and       *)
(* run.rs:2522 (a closure of another plan is refused).                           *)
EXTENDS Naturals, FiniteSets, Sequences

CONSTANTS
  Forms,        \* normal forms (what CompiledPlan's Eq and Hash see)
  Colliding,    \* forms whose hash is the same u64 key (CollKey); every other form has its own
  CollKey,
  Cells,        \* owners: a cell's FormulaInstance, and one closure a continuation of it may hold
  MaxAllocs,    \* Arc<CompiledPlan> allocations the model may make
  SweepSteps,   \* buckets sweep_expired visits per insertion (4 in the code)
  EqCheck,      \* TRUE: the code, `held.as_ref() == &plan`. FALSE: mutation, the hash alone
  PushIfAbsent, \* TRUE: the code, the key joins `sweep` only when new. FALSE: mutation
  PtrEqCheck,   \* TRUE: the code, Arc::ptr_eq before a closure runs. FALSE: mutation
  Lookup,       \* TRUE: the code, share() looks for a live equal plan first (mod.rs:929-937)
  Upgrade       \* TRUE: the code, only entries whose Weak still upgrades are candidates (933)

Caches == 1..2                      \* cache 2 is a clone of cache 1 (PlanCache derives Clone)
Allocs == 1..MaxAllocs
Keys == (Forms \ Colliding) \cup {CollKey}
KeyOf(f) == IF f \in Colliding THEN CollKey ELSE f

VARIABLES
  form,      \* allocation -> its normal form (0: not allocated yet)
  bucket,    \* cache -> key -> set of allocations it holds weakly
  present,   \* cache -> set of keys in `plans`
  sweep,     \* cache -> the `sweep` queue of keys
  cloned,    \* cache 2 exists
  inst,      \* cell -> allocation its FormulaInstance owns (0: none)
  want,      \* ghost: cell -> the normal form it was compiled for
  clos,      \* cell -> allocation a retained Closure of that cell owns (0: none)
  ranOther,  \* ghost: a closure ran in an evaluation of another plan
  freed      \* ghost: allocations whose last owner went away (their memory is gone)

vars == <<form, bucket, present, sweep, cloned, inst, want, clos, ranOther, freed>>

Strong(a) == Cardinality({c \in Cells : inst[c] = a}) + Cardinality({c \in Cells : clos[c] = a})
Live(a) == form[a] # 0 /\ Strong(a) > 0
Exists(k) == k = 1 \/ cloned

TypeOK ==
  /\ form \in [Allocs -> Forms \cup {0}]
  /\ bucket \in [Caches -> [Keys -> SUBSET Allocs]]
  /\ present \in [Caches -> SUBSET Keys]
  /\ sweep \in [Caches -> Seq(Keys)]
  /\ cloned \in BOOLEAN
  /\ inst \in [Cells -> Allocs \cup {0}] /\ clos \in [Cells -> Allocs \cup {0}]
  /\ want \in [Cells -> Forms \cup {0}]
  /\ ranOther \in BOOLEAN /\ freed \subseteq Allocs

Init ==
  /\ form = [a \in Allocs |-> 0]
  /\ bucket = [k \in Caches |-> [x \in Keys |-> {}]]
  /\ present = [k \in Caches |-> {}]
  /\ sweep = [k \in Caches |-> <<>>]
  /\ cloned = FALSE
  /\ inst = [c \in Cells |-> 0] /\ want = [c \in Cells |-> 0] /\ clos = [c \in Cells |-> 0]
  /\ ranOther = FALSE /\ freed = {}

\* sweep_expired (mod.rs:909-924), n visits, on a cache state given as <<bucket, present, sweep>>;
\* `live` is the liveness that holds while it runs
RECURSIVE SweepN(_, _, _, _, _)
SweepN(n, b, p, q, live) ==
  IF n = 0 \/ q = <<>> THEN <<b, p, q>>
  ELSE LET key == Head(q)
           kept == {a \in b[key] : a \in live}
           expired == key \notin p \/ kept = {} IN
       IF expired THEN SweepN(n - 1, [b EXCEPT ![key] = {}], p \ {key}, Tail(q), live)
                  ELSE SweepN(n - 1, [b EXCEPT ![key] = kept], p, Append(Tail(q), key), live)

\* compile ... cache.share(plan) (compile.rs:437, mod.rs:927-949) for cell c, which then owns
\* the plan instead of its previous one
Compile(k, c, f) ==
  /\ Exists(k)
  /\ LET key == KeyOf(f)
         liveNow == {a \in Allocs : Live(a)}
         kept == {a \in bucket[k][key] : a \in liveNow}
         cands == IF Upgrade THEN kept ELSE bucket[k][key]
         found == IF Lookup /\ key \in present[k]
                    THEN {a \in cands : (~EqCheck) \/ form[a] = f} ELSE {} IN
     IF found # {}
       THEN \E a \in found :
              /\ inst' = [inst EXCEPT ![c] = a]
              /\ bucket' = [bucket EXCEPT ![k][key] = kept]
              /\ UNCHANGED <<form, present, sweep>>
       ELSE \E a \in Allocs :
              /\ form[a] = 0 /\ \A x \in Allocs : form[x] = 0 => a <= x
              /\ form' = [form EXCEPT ![a] = f]
              /\ inst' = [inst EXCEPT ![c] = a]
              /\ LET b1 == [bucket[k] EXCEPT ![key] = (IF key \in present[k] THEN kept ELSE {}) \cup {a}]
                     q1 == IF PushIfAbsent /\ key \in present[k] THEN sweep[k] ELSE Append(sweep[k], key)
                     p1 == present[k] \cup {key}
                     \* the old instance is still owned while share runs
                     s == SweepN(SweepSteps, b1, p1, q1, liveNow \cup {a}) IN
                 /\ bucket' = [bucket EXCEPT ![k] = s[1]]
                 /\ present' = [present EXCEPT ![k] = s[2]]
                 /\ sweep' = [sweep EXCEPT ![k] = s[3]]
  /\ want' = [want EXCEPT ![c] = f]
  /\ UNCHANGED <<cloned, clos, ranOther>>

\* the formula is cleared: its instance is dropped
Clear(c) ==
  /\ inst[c] # 0 /\ inst' = [inst EXCEPT ![c] = 0] /\ want' = [want EXCEPT ![c] = 0]
  /\ UNCHANGED <<form, bucket, present, sweep, cloned, clos, ranOther>>

\* Instruction::Lambda (run.rs:1259-1275): a closure owning the plan, kept by a continuation
MakeClosure(c) ==
  /\ inst[c] # 0 /\ clos[c] = 0 /\ clos' = [clos EXCEPT ![c] = inst[c]]
  /\ UNCHANGED <<form, bucket, present, sweep, cloned, inst, want, ranOther>>

\* prepare_closure (run.rs:2515-2524): run it, unless it is of another plan; then it is dropped
InvokeClosure(c) ==
  /\ clos[c] # 0 /\ inst[c] # 0
  /\ (PtrEqCheck => clos[c] = inst[c])
  /\ ranOther' = (ranOther \/ form[clos[c]] # form[inst[c]])
  /\ clos' = [clos EXCEPT ![c] = 0]
  /\ UNCHANGED <<form, bucket, present, sweep, cloned, inst, want>>

DropClosure(c) ==
  /\ clos[c] # 0 /\ clos' = [clos EXCEPT ![c] = 0]
  /\ UNCHANGED <<form, bucket, present, sweep, cloned, inst, want, ranOther>>

\* evict_expired (mod.rs:899-907)
Evict(k) ==
  /\ Exists(k)
  /\ LET b1 == [x \in Keys |-> {a \in bucket[k][x] : Live(a)}]
         p1 == {x \in present[k] : b1[x] # {}} IN
     /\ bucket' = [bucket EXCEPT ![k] = [x \in Keys |-> IF x \in p1 THEN b1[x] ELSE {}]]
     /\ present' = [present EXCEPT ![k] = p1]
     /\ sweep' = [sweep EXCEPT ![k] = SelectSeq(sweep[k], LAMBDA x : x \in p1)]
  /\ UNCHANGED <<form, cloned, inst, want, clos, ranOther>>

\* PlanCache::clone(): the same weak entries, a queue of its own
CloneCache ==
  /\ ~cloned /\ cloned' = TRUE
  /\ bucket' = [bucket EXCEPT ![2] = bucket[1]]
  /\ present' = [present EXCEPT ![2] = present[1]]
  /\ sweep' = [sweep EXCEPT ![2] = sweep[1]]
  /\ UNCHANGED <<form, inst, want, clos, ranOther>>

Step == \/ \E k \in Caches, c \in Cells, f \in Forms : Compile(k, c, f)
        \/ \E c \in Cells : Clear(c) \/ MakeClosure(c) \/ InvokeClosure(c) \/ DropClosure(c)
        \/ \E k \in Caches : Evict(k)
        \/ CloneCache
StrongAfter(a) == Cardinality({c \in Cells : inst'[c] = a}) + Cardinality({c \in Cells : clos'[c] = a})
Next == Step /\ freed' = freed \cup {a \in Allocs : form'[a] # 0 /\ StrongAfter(a) = 0}
Spec == Init /\ [][Next]_vars
\* the model stops when it has no allocation left to make
Bound == \E a \in Allocs : form[a] = 0

--------------------------------------------------------------------------
SeqSet(q) == {q[n] : n \in 1..Len(q)}
\* P1: a plan handed to a formula is its own normal form, also when hashes collide.
SharedOnlyIfEqual == \A c \in Cells : inst[c] # 0 => form[inst[c]] = want[c]
\* P2: one allocation per normal form, as long as there is one cache.
OneAllocationPerForm ==
  ~cloned => \A a, b \in Allocs : (Live(a) /\ Live(b) /\ form[a] = form[b]) => a = b
\* P3: the metadata stays collectable: `sweep` holds exactly the keys of `plans`, each once,
\*     and every live plan is still in its bucket of cache 1.
SweepMatchesPlans ==
  \A k \in Caches : /\ SeqSet(sweep[k]) = present[k]
                    /\ Len(sweep[k]) = Cardinality(present[k])
                    /\ \A x \in Keys : x \notin present[k] => bucket[k][x] = {}
\* P4: a closure runs only in an evaluation of the plan that made it.
ClosureRunsOnItsOwnPlan == ~ranOther
\* P5: the interner never hands out an expired entry: a formula's plan is one that was owned
\*     all the time since it was made.
OwnersHoldLivePlans == \A c \in Cells : inst[c] # 0 => inst[c] \notin freed
==========================================================================
