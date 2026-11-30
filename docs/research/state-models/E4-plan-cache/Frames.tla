------------------------------ MODULE Frames ------------------------------
(* LET names, LAMBDA parameters, captured locals and defined-name frames in      *)
(* CalcFml.  Compile gives every name a slot (compile.rs: Lowering.scope, floor, *)
(* depth, Task::Declare/Bind/Unbind, let_call 1621, lambda 1671, name_block      *)
(* 1902); the evaluator keeps values in one `locals` vector (run.rs: Local 1248, *)
(* Store 1253, Lambda 1259, prepare_closure 2531-2537, child_slice 2417-2447).   *)
(* The model writes a formula and runs it in one walk: every expression the      *)
(* grammar allows up to MaxNodes nodes, in evaluation order.  A LAMBDA's body is *)
(* written when it is called, in the scope its definition saw.  Each binding     *)
(* made at run time gets a fresh number; the compile-time scope remembers which  *)
(* number a name means (the lexical answer), the locals vector holds what the    *)
(* slot really contains.                                                         *)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
  Names,          \* spellings of LET names and LAMBDA parameters (two allow shadowing)
  MaxNodes,       \* nodes of the formula (LET, LAMBDA, call, name use, a pair of operands)
  MaxClosures,    \* LAMBDA values made in one evaluation
  MaxDepth,       \* nesting of pending work
  StoreTruncates, \* TRUE: the code, Store(slot) forgets the locals after it (run.rs:1255)
  NameGetsFloor,  \* TRUE: the code, a defined name's formula sees no caller scope (compile.rs:1959)
  CaptureAll,     \* TRUE: the code, a LAMBDA captures all `depth()` locals (compile.rs:1707)
  UnbindAfterLet  \* TRUE: the code, LET takes its names out of scope at its end (compile.rs:1638)

VARIABLES
  scope,    \* compile: Lowering.scope, entries [n: name, slot, id: the binding it means]
  floor,    \* compile: Lowering.floor
  locals,   \* run: EvalScratch locals, entries [id: binding number, v: value]
  base,     \* run: the current frame's base
  ostack,   \* run: operand stack; a value is 0 (not callable) or a closure number
  clos,     \* closure number -> [snap: the scope its definition saw, capt: captured locals, p: parameter]
  kont,     \* pending work, innermost last
  pc,       \* "expr": an expression is to be written and run; "ret": one just left its value
  nodes, nextId, nclos,
  bad,      \* ghost: a name read a binding other than the one it lexically means
  oob       \* ghost: a slot beyond the end of `locals` (a panic in the code)

vars == <<scope, floor, locals, base, ostack, clos, kont, pc, nodes, nextId, nclos, bad, oob>>

Depth == Len(scope) - floor                 \* Lowering::depth (compile.rs:609)
Visible == SubSeq(scope, floor + 1, Len(scope))
Take(s, n) == SubSeq(s, 1, n)
Last(s) == s[Len(s)]
Pop(s) == SubSeq(s, 1, Len(s) - 1)
NoClosure == [snap |-> <<>>, capt |-> <<>>, p |-> CHOOSE n \in Names : TRUE]

Init ==
  /\ scope = <<>> /\ floor = 0 /\ locals = <<>> /\ base = 0 /\ ostack = <<>>
  /\ clos = [i \in 1..MaxClosures |-> NoClosure]
  /\ kont = <<>> /\ pc = "expr" /\ nodes = MaxNodes /\ nextId = 1 /\ nclos = 0
  /\ bad = FALSE /\ oob = FALSE

Inner == pc = "expr" /\ nodes > 0 /\ Len(kont) < MaxDepth

\* a constant
Lit ==
  /\ pc = "expr" /\ ostack' = Append(ostack, 0) /\ pc' = "ret"
  /\ UNCHANGED <<scope, floor, locals, base, clos, kont, nodes, nextId, nclos, bad, oob>>

\* a name in scope: Instruction::Local(slot) of the innermost entry with that spelling
Read(n) ==
  /\ pc = "expr" /\ \E k \in 1..Len(Visible) : Visible[k].n = n
  /\ LET k == CHOOSE x \in 1..Len(Visible) :
                 Visible[x].n = n /\ \A y \in (x + 1)..Len(Visible) : Visible[y].n # n
         e == Visible[k]
         at == base + e.slot + 1 IN
     IF at > Len(locals)
       THEN oob' = TRUE /\ ostack' = Append(ostack, 0) /\ UNCHANGED bad
       ELSE /\ bad' = (bad \/ locals[at].id # e.id)
            /\ ostack' = Append(ostack, locals[at].v) /\ UNCHANGED oob
  /\ pc' = "ret"
  /\ UNCHANGED <<scope, floor, locals, base, clos, kont, nodes, nextId, nclos>>

\* LET(n, value, body): the value first, with n not yet in scope
Let(n) ==
  /\ Inner /\ nodes' = nodes - 1
  /\ kont' = Append(kont, [k |-> "letv", n |-> n, sc |-> <<>>, fl |-> 0, bs |-> 0, fr |-> 0])
  /\ UNCHANGED <<scope, floor, locals, base, ostack, clos, pc, nextId, nclos, bad, oob>>

\* two operands in turn (a + b, the arguments of a call, a lazy argument that runs)
Pair ==
  /\ Inner /\ nodes' = nodes - 1
  /\ kont' = Append(kont, [k |-> "first", n |-> CHOOSE x \in Names : TRUE, sc |-> <<>>, fl |-> 0, bs |-> 0, fr |-> 0])
  /\ UNCHANGED <<scope, floor, locals, base, ostack, clos, pc, nextId, nclos, bad, oob>>

\* LAMBDA(p, body): Instruction::Lambda captures the frame's first `captured` locals
Lambda(p) ==
  /\ Inner /\ nclos < MaxClosures /\ nodes' = nodes - 1
  /\ LET captured == IF CaptureAll THEN Depth ELSE (IF Depth > 0 THEN Depth - 1 ELSE 0) IN
     IF base + captured > Len(locals)
       THEN oob' = TRUE /\ ostack' = Append(ostack, 0) /\ UNCHANGED <<clos, nclos>>
       ELSE /\ clos' = [clos EXCEPT ![nclos + 1] =
                          [snap |-> Visible, capt |-> SubSeq(locals, base + 1, base + captured), p |-> p]]
            /\ nclos' = nclos + 1 /\ ostack' = Append(ostack, nclos + 1) /\ UNCHANGED oob
  /\ pc' = "ret"
  /\ UNCHANGED <<scope, floor, locals, base, kont, nextId, bad>>

\* callee(argument): the callee's value, then the argument's, then Instruction::Invoke
Call ==
  /\ Inner /\ nodes' = nodes - 1
  /\ kont' = Append(kont, [k |-> "callee", n |-> CHOOSE x \in Names : TRUE, sc |-> <<>>, fl |-> 0, bs |-> 0, fr |-> 0])
  /\ UNCHANGED <<scope, floor, locals, base, ostack, clos, pc, nextId, nclos, bad, oob>>

\* a defined name: Instruction::Name runs its body in a frame of its own (run.rs:1288-1313),
\* compiled with the floor raised (compile.rs:1959)
UseName ==
  /\ Inner /\ nodes' = nodes - 1
  /\ kont' = Append(kont, [k |-> "name", n |-> CHOOSE x \in Names : TRUE, sc |-> <<>>,
                           fl |-> floor, bs |-> base, fr |-> Len(locals)])
  /\ floor' = IF NameGetsFloor THEN Len(scope) ELSE floor
  /\ base' = Len(locals)
  /\ UNCHANGED <<scope, locals, ostack, clos, pc, nextId, nclos, bad, oob>>

\* an expression left its value: do what was waiting for it
Return ==
  /\ pc = "ret" /\ kont # <<>>
  /\ LET K == Last(kont)  v == Last(ostack) IN
     CASE K.k = "letv" ->                       \* Task::Declare, Instruction::Store(slot)
            LET slot == Depth  at == base + slot IN
            /\ IF at > Len(locals)
                 THEN oob' = TRUE /\ locals' = Append(locals, [id |-> nextId, v |-> v])
                 ELSE /\ locals' = Append(IF StoreTruncates THEN Take(locals, at) ELSE locals,
                                          [id |-> nextId, v |-> v])
                      /\ UNCHANGED oob
            /\ scope' = Append(scope, [n |-> K.n, slot |-> slot, id |-> nextId])
            /\ nextId' = nextId + 1 /\ ostack' = Pop(ostack)
            /\ kont' = Append(Pop(kont), [K EXCEPT !.k = "letb"]) /\ pc' = "expr"
            /\ UNCHANGED <<floor, base, clos, nclos, bad>>
       [] K.k = "letb" ->                       \* Task::Unbind(1): compile only, locals stay
            /\ scope' = IF UnbindAfterLet THEN Pop(scope) ELSE scope
            /\ kont' = Pop(kont)
            /\ UNCHANGED <<floor, locals, base, ostack, clos, pc, nextId, nclos, bad, oob>>
       [] K.k = "first" ->
            /\ ostack' = Pop(ostack) /\ kont' = Pop(kont) /\ pc' = "expr"
            /\ UNCHANGED <<scope, floor, locals, base, clos, nextId, nclos, bad, oob>>
       [] K.k = "callee" ->
            /\ kont' = Append(Pop(kont), [K EXCEPT !.k = "arg"]) /\ pc' = "expr"
            /\ UNCHANGED <<scope, floor, locals, base, ostack, clos, nextId, nclos, bad, oob>>
       [] K.k = "arg" ->                        \* prepare_closure (run.rs:2531-2537)
            LET f == ostack[Len(ostack) - 1] IN
            IF f = 0
              THEN /\ ostack' = Append(Pop(Pop(ostack)), 0) /\ kont' = Pop(kont)
                   /\ UNCHANGED <<scope, floor, locals, base, clos, pc, nextId, nclos, bad, oob>>
              ELSE /\ locals' = locals \o clos[f].capt \o <<[id |-> nextId, v |-> v]>>
                   /\ scope' = Append(clos[f].snap, [n |-> clos[f].p, slot |-> Len(clos[f].snap), id |-> nextId])
                   /\ floor' = 0 /\ base' = Len(locals)
                   /\ kont' = Append(Pop(kont), [k |-> "body", n |-> K.n, sc |-> scope, fl |-> floor,
                                                  bs |-> base, fr |-> Len(locals)])
                   /\ ostack' = Pop(Pop(ostack)) /\ nextId' = nextId + 1 /\ pc' = "expr"
                   /\ UNCHANGED <<clos, nclos, bad, oob>>
       [] K.k = "body" ->                       \* child_slice: locals.truncate(frame), base back
            /\ locals' = Take(locals, K.fr) /\ scope' = K.sc /\ floor' = K.fl /\ base' = K.bs
            /\ kont' = Pop(kont)
            /\ UNCHANGED <<ostack, clos, pc, nextId, nclos, bad, oob>>
       [] K.k = "name" ->
            /\ locals' = Take(locals, K.fr) /\ floor' = K.fl /\ base' = K.bs /\ kont' = Pop(kont)
            /\ UNCHANGED <<scope, ostack, clos, pc, nextId, nclos, bad, oob>>
  /\ UNCHANGED nodes

Next == Lit \/ Pair \/ Call \/ UseName \/ Return \/ \E n \in Names : Read(n) \/ Let(n) \/ Lambda(n)
Spec == Init /\ [][Next]_vars

--------------------------------------------------------------------------
\* P1: a LET name or parameter never resolves to a binding of another scope.
NameMeansItsOwnBinding == ~bad
\* P2: no slot points past the locals (would be an index panic).
SlotsInRange == ~oob
\* P3: when the formula is done, nothing is left pending: one value, no frame, no scope.
EndsClean == (pc = "ret" /\ kont = <<>>) => (Len(ostack) = 1 /\ scope = <<>> /\ floor = 0 /\ base = 0)
==========================================================================
