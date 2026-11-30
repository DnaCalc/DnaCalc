----------------------------- MODULE Templates -----------------------------
(* A formula's plan against the workbook's names: the engine's template cache    *)
(* (calc-engine state.rs:411-419 `templates`, recalc.rs:1307-1312 and 3363-3388),*)
(* the name-binding proofs a plan keeps (read.rs:342-399 `name_proof`), their    *)
(* check (contract.rs:1362-1378 `name_bindings_valid`), the rebind of a changed  *)
(* name's users (edit.rs:629-642), the name table's ids and versions             *)
(* (calc-doc-model name_table.rs) and the host's rebuild on a table change       *)
(* (calc-host command.rs:1287-1289).  Every cell holds the same text, `=N`: one  *)
(* template key, kept per sheet (recalc.rs:3356), on two sheets.                 *)
EXTENDS Naturals, FiniteSets

CONSTANTS
  CellsOn1, CellsOn2, \* formula cells on sheet 1 and on sheet 2
  Defs,            \* formula texts a name N can be given
  MaxEdits,        \* name and table edits
  CheckProbes,     \* TRUE: the code, every probed key must still find the same name
  RebindNamespace, \* TRUE: the code, users of a changed key are found by key (namespace_dependents)
  HostRebuilds,    \* TRUE: the code, calc-host rebuilds the engine when a table changed
  PerSheet         \* TRUE: the code, templates are kept per sheet. FALSE: mutation, one for all

Cells == CellsOn1 \cup CellsOn2
Sheets == {"s1", "s2"}
Scopes == Sheets \cup {"wb"}
SheetOf(c) == IF c \in CellsOn1 THEN "s1" ELSE "s2"
Slot(s) == IF PerSheet THEN s ELSE "s1"          \* where a sheet's template is kept
Ids == 1..MaxEdits
NoPlan == [sh |-> "s1", fs |-> 0, pw |-> FALSE, fw |-> 0, res |-> 0, ver |-> 0, rsc |-> "wb", means |-> <<"none", 0>>]

VARIABLES
  at,        \* scope -> id of the name N defined there (0: none): the table's lookup_key
  def,       \* id -> its formula text (0: removed)
  ver,       \* id -> binding_version
  sc,        \* id -> scope
  nextId, nextVer,
  table,     \* extent of the table called N (0: there is none)
  held,      \* cell -> the plan its instance owns
  pending,   \* cell -> it waits to be bound
  template,  \* sheet -> the plan kept for the template key
  dirty,     \* name_templates_dirty
  edits

vars == <<at, def, ver, sc, nextId, nextVer, table, held, pending, template, dirty, edits>>

\* compile now on sheet s: what `resolve` finds (compile.rs:562-606) and the proof it leaves
Fresh(s) ==
  IF at[s] # 0
    THEN [sh |-> s, fs |-> at[s], pw |-> FALSE, fw |-> 0, res |-> at[s], ver |-> ver[at[s]],
          rsc |-> s, means |-> <<"name", def[at[s]]>>]
  ELSE IF at["wb"] # 0
    THEN [sh |-> s, fs |-> 0, pw |-> TRUE, fw |-> at["wb"], res |-> at["wb"], ver |-> ver[at["wb"]],
          rsc |-> "wb", means |-> <<"name", def[at["wb"]]>>]
  ELSE [sh |-> s, fs |-> 0, pw |-> TRUE, fw |-> 0, res |-> 0, ver |-> 0, rsc |-> "wb",
        means |-> IF table # 0 THEN <<"table", table>> ELSE <<"#NAME?", 0>>]

\* name_bindings_valid (contract.rs:1362-1378): the probes are the plan's own
Valid(p) ==
  /\ CheckProbes => (at[p.sh] = p.fs /\ (p.pw => at["wb"] = p.fw))
  /\ p.res # 0 => (def[p.res] # 0 /\ ver[p.res] = p.ver /\ sc[p.res] = p.rsc)

\* edit.rs:629-642: the formulas that probed the key, and those bound to the name now at it
Users(scope) ==
  {c \in Cells : held[c] # NoPlan /\
     \/ RebindNamespace /\ (scope = held[c].sh \/ (scope = "wb" /\ held[c].pw))
     \/ at[scope] # 0 /\ held[c].res = at[scope]}

Init ==
  /\ at = [s \in Scopes |-> 0] /\ def = [i \in Ids |-> 0] /\ ver = [i \in Ids |-> 0]
  /\ sc = [i \in Ids |-> "wb"] /\ nextId = 1 /\ nextVer = 1 /\ table = 0
  /\ held = [c \in Cells |-> NoPlan] /\ pending = [c \in Cells |-> TRUE]
  /\ template = [s \in Sheets |-> NoPlan] /\ dirty = FALSE /\ edits = 0

\* NameTable::set_formula (name_table.rs:266-298) committed through the engine
SetName(scope, d) ==
  /\ edits < MaxEdits /\ edits' = edits + 1
  /\ IF at[scope] = 0
       THEN /\ at' = [at EXCEPT ![scope] = nextId] /\ def' = [def EXCEPT ![nextId] = d]
            /\ ver' = [ver EXCEPT ![nextId] = nextVer] /\ sc' = [sc EXCEPT ![nextId] = scope]
            /\ nextId' = nextId + 1 /\ nextVer' = nextVer + 1
            /\ pending' = [c \in Cells |-> pending[c] \/ c \in Users(scope)]
       ELSE IF def[at[scope]] = d
         THEN UNCHANGED <<at, def, ver, sc, nextId, nextVer, pending>>
         ELSE /\ def' = [def EXCEPT ![at[scope]] = d] /\ ver' = [ver EXCEPT ![at[scope]] = nextVer]
              /\ nextVer' = nextVer + 1
              /\ pending' = [c \in Cells |-> pending[c] \/ c \in Users(scope)]
              /\ UNCHANGED <<at, sc, nextId>>
  /\ dirty' = TRUE
  /\ UNCHANGED <<table, held, template>>

RemoveName(scope) ==
  /\ edits < MaxEdits /\ edits' = edits + 1 /\ at[scope] # 0
  /\ def' = [def EXCEPT ![at[scope]] = 0] /\ at' = [at EXCEPT ![scope] = 0]
  /\ nextVer' = nextVer + 1
  /\ pending' = [c \in Cells |-> pending[c] \/ c \in Users(scope)]
  /\ dirty' = TRUE
  /\ UNCHANGED <<ver, sc, nextId, table, held, template>>

\* SetTables: the engine itself does nothing (edit.rs:408); the host rebuilds it
SetTable(e) ==
  /\ edits < MaxEdits /\ edits' = edits + 1 /\ table # e
  /\ table' = e
  /\ IF HostRebuilds
       THEN /\ template' = [s \in Sheets |-> NoPlan] /\ dirty' = FALSE
            /\ pending' = [c \in Cells |-> TRUE]
            /\ UNCHANGED held
       ELSE UNCHANGED <<template, dirty, pending, held>>
  /\ UNCHANGED <<at, def, ver, sc, nextId, nextVer>>

\* a formula is typed again in a cell
Enter(c) ==
  /\ ~pending[c] /\ pending' = [pending EXCEPT ![c] = TRUE]
  /\ UNCHANGED <<at, def, ver, sc, nextId, nextVer, table, held, template, dirty, edits>>

\* recalc.rs:1307-1312: a committed name operation makes the next bind drop invalid templates
Collect ==
  /\ dirty /\ dirty' = FALSE
  /\ template' = [s \in Sheets |-> IF Valid(template[s]) THEN template[s] ELSE NoPlan]
  /\ UNCHANGED <<at, def, ver, sc, nextId, nextVer, table, held, pending, edits>>

\* recalc.rs:3363-3388: reuse the template's plan when its proofs hold, else compile
Bind(c) ==
  /\ pending[c] /\ ~dirty
  /\ LET k == Slot(SheetOf(c))
         plan == IF template[k] # NoPlan /\ Valid(template[k]) THEN template[k] ELSE Fresh(SheetOf(c)) IN
     /\ held' = [held EXCEPT ![c] = plan] /\ template' = [template EXCEPT ![k] = plan]
  /\ pending' = [pending EXCEPT ![c] = FALSE]
  /\ UNCHANGED <<at, def, ver, sc, nextId, nextVer, table, dirty, edits>>

Next == \/ \E s \in Scopes, d \in Defs : SetName(s, d)
        \/ \E s \in Scopes : RemoveName(s)
        \/ \E e \in 0..2 : SetTable(e)
        \/ \E c \in Cells : Enter(c) \/ Bind(c)
        \/ Collect
Spec == Init /\ [][Next]_vars

--------------------------------------------------------------------------
\* P: a formula that is not waiting to be bound holds a plan that means what compiling it
\*    now would mean (the name it resolves to, that name's formula, or the table).
BoundPlansAreCurrent == \A c \in Cells : ~pending[c] => held[c].means = Fresh(SheetOf(c)).means
\* P: two formulas share a plan only when it is right for both.
SharedPlanIsRightForBoth ==
  \A c, d \in Cells : (~pending[c] /\ ~pending[d] /\ held[c] = held[d])
                       => (held[c].means = Fresh(SheetOf(c)).means /\ held[c].means = Fresh(SheetOf(d)).means)
==========================================================================
