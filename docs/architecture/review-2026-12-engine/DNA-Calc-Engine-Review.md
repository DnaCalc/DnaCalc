# DNA Calc · From formula text to a published value

**Engine review · Updated 22 December 2026** · [Implementation and Lean baseline, 20 December](https://github.com/DnaCalc/DnaCalc/tree/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d) · [Specialisation study, 22 December](https://github.com/DnaCalc/DnaCalc/tree/a8d4dd30e11470b7ce1e4c491b0c647855ae3644)

**The design decision.** Let CalcFml compile what a formula can do with its remaining inputs. Let CalcEngine decide when it must run, which observations it can reuse and who may publish the answer. Share the program, the work and the evidence at independently justified scopes.

**Start with §21 for the measurements.** At 1,024 rows the formula instances in column C shared one plan per workbook. Repeating an identical denominator took 499 ms in the initial calculation. Factoring it into a helper took 16 ms. Following an edit, checking the C results for freshness alone took 87 ms versus 0.57 ms. These are median times on two authored workbooks. The proposed optimiser has yet to be implemented.

| Route through the report | Chapters | Question |
|---|---|---|
| Engine and findings | 01–09 | How do formulas become visible values, and where can a wrong answer pass validation? |
| First formal models | 10–14 | What can Lean check independently of the Rust design? |
| Research extension | 15–19 | How did partial evaluation become a way of designing compilers, spreadsheet functions and incremental programs? |
| Proposed implementation | 20–23 | Which holes can be matched, which computations can be shared and when must execution resume normally? |
| Proof, research and decisions | 24–26 | Which transformations can be checked, which hypotheses are worth testing and what should ship first? |

**Reading the evidence.** Chapters 01–14 preserve the December 20 review. Chapters 15–26 report separate research, new measurements, focused reproductions and proposals against the December 22 pin. A recommendation in the later chapters does not imply that the corresponding change has been made.

---

**Code review and first Lean experiments** · 20 December 2026 · Windows x64 · [d1a8e99ee](https://github.com/DnaCalc/DnaCalc/tree/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d)

> **The most consequential defect I found is a wrong answer that passes validation.** With B2 and B3 both ultimately 5, `SUM(INDIRECT("B2:B3")*10)` returned **55** on its first calculation and **100** on the next. The first result had a freshness claim. The calculation waited for the right cell and then lost the operation that should have been applied to it.

## 01 · Decisions and reading guide

Keep the split. CalcFml knows what a formula denotes and how to execute it. CalcEngine decides which work is due, what that execution may observe and when its effects and results become visible. The highest-return improvements are at the points where one stage compresses information the next stage still needs.

| Order | Decision | Evidence and first regression |
|---|---|---|
| 1 | Preserve unfinished work across waits. Treat a scheduler quantum as unobservable to a deterministic formula. | **F1–F3**. Wrong arithmetic on first pass, a lost MAP child and a WEEKNUM result that depends on slicing. |
| 2 | Require a reason that two formulas may share a binding. Decline the shortcut when context is unresolved. | **B1–B2**. Tracing changes one 3-D sum. Two tables share the first table's value and dependency. |
| 3 | Preserve every reason for an edge and every outstanding demand. | **G1–G3**. A disappearing spill edge leaves 11 where a rebuild gives 14. A scoped pass masks remaining work. |
| 4 | Make reference rewriting and the calculation environment part of correctness. | **R1–R3, N1–N2**. Copy can silently change sheets. Live and isolated save calculations can disagree on the bits. |
| 5 | Keep the evidence trustworthy. | **A1–A4**. Separate a freshness claim from correctness, a truncated trace from skipped work, and a caller precondition from an enforced guarantee. |

**For a first code walk**, read sections 02–04. **For triage**, read 05–09. **For the formal pilot**, start at 10. Section 13 contains the exact Lean input. Section 14 records test scope, revisions and sources. IDs in this review identify examples locally. They are not tracker assignments.

### Target and evidence

The [project goal](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/README.md) is Windows Excel behaviour across deployment platforms, including existing workbook artifacts and add-ins. [Architecture](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/plan/DNA_CALC_REIMPLEMENTATION_PLAN.md), [current programme](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/plan/BULK_PORT_PLAN.md), [working rules](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/AGENTS.md) and [clean-room policy](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/plan/CLEAN_ROOM.md) set further constraints. Keep one production evaluator, graph, command route, capture lineage and verdict path. The owner supplies mutable state. Preserve formulas, errors, provenance and unsupported cases. A portable implementation should make its capabilities explicit. A requested numeric target is not itself proof of bit parity.

I treated the executable paths as authoritative about the current implementation. The [recalculation contract](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/architecture/RECALC_CONTRACT.md) distinguishes a deterministic policy from measured Excel behaviour. I use the same distinction throughout.

- **Reproduced** means I executed the stated public Rust path against the pinned build. **Control** identifies what changed. A statically traced host consequence is labelled separately.
- **Excel documented** means a Microsoft source states the relevant behaviour. **Repository evidence** means the project records a prior observation. **Open** needs an experiment. No new Excel instance or add-in provider was used.
- **Model theorem** means Lean checked a statement about the explicit definitions in section 13. Rust agreement is measured separately. No claim here certifies an entire crate or establishes an Excel match rate.

## 02 · Code map

Paths in the source links are pinned to the reviewed commit. **F** starts at `crates/calc-fml/src`, **E** at `crates/calc-engine/src`. The labels include the starting line so the same map works in an editor. There are 32 Rust source files under F (30,244 lines) and 30 under E (29,457 lines), including inline tests and comments. The map follows execution rather than file size.

### Ownership and lifetimes

| Lifetime | What owns the state | Why it matters |
|---|---|---|
| Document revision | Host supplies an immutable `ModelRoot`. Sheet IDs, inputs, names, arrays, tables and metadata live on this side. | The engine sees a snapshot. It does not own workbook authoring. A second root can have the same revision number. |
| Engine session | [E · state.rs 362](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L362) `EngineState`, [E · state.rs 21](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L21) `FormulaNode`, [E · graph.rs 406](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/graph.rs#L406) `ReverseIndex`, [E · results.rs 1](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/results.rs#L1) result storage. | Bindings, reverse edges, dirty requirements, old results, spill ownership, input epochs and templates can outlive a pass. |
| Shareable expression | [F · eval/mod.rs 91](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L91) `CompiledPlan`, [F · eval/mod.rs 1047](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L1047) `PlanCache`, [F · eval/mod.rs 1131](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L1131) `FormulaInstance`. | A plan describes instructions and bound operands. An instance places them at an anchor. Sharing a plan need not imply sharing a value. |
| Calculation command and pass | [E · recalc.rs 448](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L448) `RecalcWork`, [E · recalc.rs 683](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L683) `EvalShared`, [E · contract.rs 73](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/contract.rs#L73) `InvocationId`. | Scope, selection, cut of external inputs, destination, pass, order, staging, waits and service policy qualify each calculation. |
| Active formula | [E · recalc.rs 599](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L599) `EvalLocal`, [F · eval/run.rs 453](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L453) `EvalContinuation`, [F · eval/mod.rs 1502](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L1502) `EvalScratch`, [F · eval/context.rs 142](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/context.rs#L142) `FormulaEvaluationContext`. | Suspended operations, local slots, random and week state, read evidence and user effects determine what can safely resume. |
| Published view | [E · result.rs 200](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/result.rs#L200) `FormulaResult`, [E · contract.rs 422](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/contract.rs#L422) `ReadCertificate`, [E · contract.rs 561](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/contract.rs#L561) `ResultStamp`, [E · spill.rs 221](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/spill.rs#L221) `SpillIndex`. | A displayed result can be historical, imported, calculated, refused or qualified by boundary reads. Ask what the claim proves before using it. |

### CalcFml in execution order

| Stop | Read here | Question to answer |
|---|---|---|
| 1 · Syntax | [F · syntax/lexer.rs 10](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/syntax/lexer.rs#L10), [F · syntax/parser.rs 34](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/syntax/parser.rs#L34), [F · syntax/parser.rs 206](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/syntax/parser.rs#L206), [F · assist.rs 20](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/assist.rs#L20) | The lossless tree keeps tokens, trivia, diagnostics and UTF-16 editor spans. Explicit parser tasks handle precedence and nesting. Whitespace can mean intersection. Recoverable syntax is useful even when entry must fail. |
| 2 · Entry | [F · eval/entry.rs 156](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/entry.rs#L156), [F · eval/reading.rs 83](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/reading.rs#L83), [F · eval/legacy.rs 1](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/legacy.rs#L1) | Did this come from typed A1, typed R1C1 or stored file text? The notation decision consults identifiers, local bindings and ranges. Stored names, future-function prefixes and legacy intersection rules must survive this distinction. |
| 3 · Binding | [F · reference/bind.rs 476](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/bind.rs#L476), [F · reference/bind.rs 745](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/bind.rs#L745), [F · reference/bind.rs 824](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/bind.rs#L824), [F · reference/structured.rs 319](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/structured.rs#L319) | Resolve sheet identity, spans, areas, structured selectors and names through `ReferenceCatalog`. Separate absolute axes from offsets. The host's sheet order and the table containing the anchor can determine the answer. |
| 4 · Placement and edits | [F · reference/mod.rs 264](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/mod.rs#L264), [F · reference/mod.rs 304](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/mod.rs#L304), [F · reference/transform.rs 764](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/transform.rs#L764), [F · reference/transform.rs 1172](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/transform.rs#L1172), [F · reference/tracked.rs 118](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/tracked.rs#L118) | Checked placement, wrapping where required, structural rewrite, notation conversion and an add-in's retained reference have different contracts. A shared coordinate pair is insufficient to express all five. |
| 5 · Lowering | [F · eval/compile.rs 464](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/compile.rs#L464), [F · eval/compile.rs 752](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/compile.rs#L752), [F · eval/mod.rs 800](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L800) | Validate the requested route, bind sites, lower via explicit tasks to instructions and subsidiary blocks, track call and binding proofs. Lazy operands must remain selectable. Preserve distinctions such as omission, argument origin and root position. |
| 6 · Scope | [F · eval/compile.rs 1583](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/compile.rs#L1583), [F · eval/compile.rs 1885](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/compile.rs#L1885), [F · eval/compile.rs 1930](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/compile.rs#L1930), [F · eval/compile.rs 2159](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/compile.rs#L2159), [F · eval/closure.rs 1](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/closure.rs#L1) | Separate worksheet/workbook names, sequential LET bindings, lambda parameters and captured values. A callable value is distinct from invoking a syntactically named function. |
| 7 · Execution | [F · eval/run.rs 621](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L621), [F · eval/run.rs 1277](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L1277), [F · eval/run.rs 1870](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L1870), [F · eval/run.rs 2090](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L2090) | One slice reconstructs borrowed services. The cursor drives a stack machine. Admission decides how an argument is read, coerced, intersected, passed as a reference or lifted. CalcFunc supplies operator and function kernels. |
| 8 · Array and control paths | [F · eval/lift.rs 12](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/lift.rs#L12), [F · eval/run.rs 2590](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L2590), [F · eval/run.rs 3022](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L3022), [F · eval/run.rs 3330](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L3330), [F · eval/run.rs 3496](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L3496) | Track shape, singleton expansion, padding, lazy branch masks, element faults, child cursors and which result remains a reference. A missing coordinate, empty cell and pending producer differ. |
| 9 · Effects and evidence | [F · callable.rs 16](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/callable.rs#L16), [F · eval/run.rs 1000](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L1000), [F · rtd.rs 108](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/rtd.rs#L108), [F · eval/mod.rs 1302](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L1302), [F · eval/mod.rs 1440](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L1440) | Provider bindings are checked separately from executable implementations. The evaluator reports actual calls and outcomes. Its optional node trace has different completeness guarantees. |

### CalcEngine in execution order

| Stop | Read here | Input → decision → durable consequence |
|---|---|---|
| 1 · Open | [E · state.rs 842](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L842), [E · state.rs 983](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L983), [E · result.rs 32](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/result.rs#L32) | Build nodes from authored inputs. Retain file caches explicitly. A cache is display or qualified boundary evidence and has no producing evaluation. |
| 2 · Edit | [E · edit.rs 268](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/edit.rs#L268), [E · edit.rs 622](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/edit.rs#L622), [E · edit.rs 961](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/edit.rs#L961), [E · structural.rs 98](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/structural.rs#L98) | Stage changes against the base. Inspect old readers, name watches, areas, moves and spill effects. Apply the authored batch and commit the prepared change together. Keep the next model and engine paired. |
| 3 · Admit | [E · recalc.rs 1321](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L1321), [E · recalc.rs 1413](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L1413), [E · recalc.rs 1461](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L1461), [E · recalc.rs 1490](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L1490) | Check currency, examine invalid certificates, bind pending nodes, expand volatility and numeric-mode effects, select scope and demand. An admission receipt precedes values. |
| 4 · Bind to a workbook | [E · recalc.rs 3492](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L3492), [E · read.rs 672](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/read.rs#L672), [E · recalc.rs 3665](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L3665), [E · state.rs 1688](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L1688) | Resolve the source anchor, try the batch spelling cache and persistent template cache, or compile through CalcFml. Place the instance, derive static prerequisites, file reverse edges and watches. |
| 5 · Reachability | [E · graph.rs 121](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/graph.rs#L121), [E · graph.rs 515](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/graph.rs#L515), [E · recalc.rs 4006](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L4006), [E · recalc.rs 4406](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L4406) | Direct cells, rectangles, axes, sheet spans and names enter distinct indexes. Block queries find candidate readers. Shared groups avoid materialising every producer–reader pair in typical workloads. |
| 6 · Order | [E · recalc.rs 4580](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L4580), [E · recalc.rs 4695](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L4695), [E · recalc.rs 4763](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L4763), [E · recalc.rs 4889](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L4889), [E · recalc.rs 5344](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L5344) | Build readiness order. For cycles compute strongly connected components (SCCs), then apply iteration and reader-order policy. Interest may promote eligible work within fences. |
| 7 · Run | [E · recalc.rs 2130](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L2130), [E · recalc.rs 2218](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L2218), [E · recalc.rs 7029](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L7029), [E · recalc.rs 7416](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L7416), [E · read.rs 1731](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/read.rs#L1731), [E · read.rs 2225](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/read.rs#L2225) | Construct the reader and pass services. Source literals, staged formulas, permitted published values, overlays and missing producers through the same evaluator. Record what was actually consumed. |
| 8 · Defer or place | [E · recalc.rs 2332](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L2332), [E · recalc.rs 6070](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L6070), [E · recalc.rs 7947](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L7947), [E · recalc.rs 8194](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L8194), [E · recalc.rs 8332](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L8332) | Park a wait, register an external continuation, or place a scalar, legacy array or spill. Discover dynamic reads, obstruction watches and absence obligations. Spill dimensions can require a further wave. |
| 9 · Check and publish | [E · recalc.rs 6306](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L6306), [E · recalc.rs 6917](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L6917), [E · recalc.rs 2922](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L2922), [E · recalc.rs 3145](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L3145), [E · state.rs 1341](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L1341) | Stage, validate, repair or refuse, publish an eligible prefix or finish, and expose a delta and qualified stamp. Prefix publication makes an all-or-nothing description of the whole command inaccurate. |
| 10 · Interrupt or reuse | [E · recalc.rs 1948](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L1948), [E · pinned.rs 25](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/pinned.rs#L25), [E · detached_work.rs 1](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/detached_work.rs#L1), [E · data_table.rs 145](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/data_table.rs#L145), [E · linked.rs 99](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/linked.rs#L99) | Supersession, save, detached expressions, what-if substitutions and linked snapshots need independent identities and a declared policy for the inherited inputs. |

## 03 · Follow three formulas

### Ordinary fill, then an edit

Start with A1 = 5, B1 = `A1*2` and C1 = `SUM(B1:B2)`. Fill B1 down. Ask four different questions.

1. **Which cells are named?** At B1 and B2 the left operand is one column back on the same row. The relative plan can be shared. Placement at B2 must point to A2. C1 reads the two-cell area. See [F · reference/template.rs 41](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/template.rs#L41), [F · eval/mod.rs 1183](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L1183) and [E · recalc.rs 3696](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L3696).
2. **Which readers might change?** An A2 edit seeds B2 through the cell index. The rectangle index finds C1 through B2. Name-resolution misses, shape and visibility can be relevant even where the number does not change. See [E · edit.rs 742](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/edit.rs#L742), [E · graph.rs 585](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/graph.rs#L585) and [E · recalc.rs 4041](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L4041).
3. **What input was actually used?** When the owner runs `begin_recalc → step → finish`, B2 consumes the new literal. C1 can use staged B2 and admissible B1. The read span and versions are recorded at evaluation time, including across slices. See [E · read.rs 2318](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/read.rs#L2318), [E · recalc.rs 7082](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L7082) and [E · contract.rs 1048](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/contract.rs#L1048).
4. **What may be claimed?** The stamp separates producing invocation, requirements and supporting reads. Publication changes the result view. An out-of-scope cached read imposes a qualification on downstream results. See [E · contract.rs 1420](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/contract.rs#L1420), [E · state.rs 1341](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L1341) and the [boundary-cache test](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/tests/acceptance.rs#L5949).

**Why this matters.** A reverse edge answers who to wake. A certificate answers whether recorded observations remain admissible. Neither proves that the evaluator performed the right arithmetic. They catch different bugs and can fail independently.

### A dynamic reference and a late producer

At A1 use `SUM(INDIRECT("B2:B3")*10)` as a dynamic formula. B2 holds 5. B3 is `C3+1`, C3 is `D3+1`, and D3 is the formula `3`. The chain ensures the dynamic reader can get there first. No initial direct reference in A1's syntax requires that B3 has already run.

| Moment | Information that should survive | Observation at this revision |
|---|---|---|
| Resolve | A dependency on B2:B3 and the identity of any missing producer | The text resolves. One value is available and one must wait. |
| Lift | Two element computations, one pending | The pending result is represented by an unread cell marker. It no longer says “multiply by 10”. |
| Resume | Apply the unfinished operation to 5 before the reduction | The available 50 is joined by the raw 5. SUM produces 55. |
| Publish | A value, read certificate and learned dependency | The first value validates. The next ordinary workbook calculation returns 100. A test that warms the engine before checking can miss the fault. |

The result at each internal point is a source-level explanation of the measured public results. The direct CalcFml control exposed the array itself. The engine test observed the scalar and the stamp. Inspect [F · eval/cells.rs 306](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/cells.rs#L306), [F · eval/run.rs 2885](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L2885), [F · eval/cells.rs 255](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/cells.rs#L255), [E · read.rs 2227](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/read.rs#L2227) and [E · recalc.rs 7837](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L7837).

### A workbook containing an add-in

Take `IF(A1,MyQuote(B1),0)`. This is a walkthrough, not a live provider test. Binding a provider is different from calling it. A registration or negative lookup can have to be watched when the branch is cold. The dead branch must not enter the provider or acquire a live subscription solely because it was compiled.

- **Bind.** [F · callable.rs 29](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/callable.rs#L29) and [F · eval/compile.rs 1532](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/compile.rs#L1532) record what resolved, including failed probes. [E · state.rs 719](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L719) rechecks registrations. A changed provider can invalidate a plan even if no cell was edited.
- **Admit.** [F · eval/context.rs 57](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/context.rs#L57) separates formula dependencies, cached macro observations, registered worksheet callbacks and diagnostic reads. The request also names its purpose and facet. A by-reference argument may be handed over unread. [F · callable.rs 41](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/callable.rs#L41) records permission for this, provisional execution, cached reads and concurrency.
- **Invoke.** [F · eval/run.rs 1000](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L1000) runs the user call. A callback requiring an uncalculated precedent can authorise a new semantic evaluation. A physical yield must retain the same occurrence and its effects. The XLL uncalculated-return case, async handle completion, a VBA cached read and a pushed RTD value each need a different transcript.
- **Resume or retire.** [E · external.rs 55](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/external.rs#L55), [E · external.rs 85](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/external.rs#L85) and [E · recalc.rs 8435](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L8435) tie returns to admitted work. [F · rtd.rs 108](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/rtd.rs#L108) admits ordered topic updates. [E · state.rs 782](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L782) invalidates readers. [F · reference/tracked.rs 118](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/tracked.rs#L118) separates stored references from an invocation's view.
- **Publish and cancel.** [E · recalc.rs 2922](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L2922) can expose a completed prefix before a callback observes it. Revocation stops a late result from winning. It cannot undo arbitrary work the provider already performed.

This is where to test XLL, COM/VBA, RTD, asynchronous and JavaScript-backed integrations at the portable boundary. The native ABIs, registration adapters, thread apartments and script runtimes require separate integration evidence. The core review cannot establish full add-in coverage. See the [XLL/COM](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/architecture/XLL_COM_HOSTING.md), [async](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/architecture/ASYNC_IN_CELLS.md) and [Office.js](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/architecture/OFFICE_JS_MAP.md) designs.

## 04 · The engine's less obvious rules

### Calculation has more than one notion of “done”

| State | How to inspect it | Trap |
|---|---|---|
| Work seeded | [E · state.rs 954](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L954) `needs_recalc`, [E · state.rs 967](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L967) `needs_recalc_for_state` | These examine pending and range re-demand with special exclusions. They can miss an unsatisfied transitive obligation. |
| Cell demanded | [E · contract.rs 316](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/contract.rs#L316) `required` versus `satisfied`, [E · state.rs 1316](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L1316) `calculation_required_at` | A scoped command can finish and leave work elsewhere. |
| Pass made progress | [E · recalc.rs 312](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L312) `Pending`, `Waiting`, `Complete`, `Failed` | Waiting on an external return differs from a finite step ending. A successful step is not itself publication. |
| Result installed | [E · result.rs 200](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/result.rs#L200) and [E · recalc.rs 3145](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L3145) | Look at origin, pass, input versions and destination. A retained display value can outlive the proof supporting it. |
| Freshness claimed | [E · contract.rs 1420](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/contract.rs#L1420), [E · state.rs 1341](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L1341) | A qualifying stamp can validate the wrong expression if a cache key discarded context, or the wrong value if a continuation lost work. |

**Negative evidence matters.** A blank may be empty, hidden behind a missing producer, outside the admitted boundary or in a possible future spill. [F · reference/read.rs 131](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/read.rs#L131) distinguishes supplied runs from missing ones. [E · contract.rs 1535](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/contract.rs#L1535) checks absences. [E · recalc.rs 3956](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L3956) accounts for possible growth. For stability the engine must track where a value did *not* exist as well as what existed. A blank, an omitted argument, empty text, an unloaded cell and a worksheet error have distinct consequences.

**Iteration is a policy, not an algebraic fixed point.** [E · recalc.rs 1232](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L1232) seeds values. [E · recalc.rs 4695](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L4695) orders components. [E · read.rs 1803](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/read.rs#L1803) controls which value can be seen during a sweep. [E · recalc.rs 5755](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L5755) and [E · recalc.rs 5839](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L5839) implement further passes and change tests. Iteration-off held results, initial caches, ordering, maximum iterations and the change threshold can all be observable. [E · recalc.rs 7125](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L7125) explicitly withholds the ordinary freshness claim on the legacy iterative and what-if paths. A what-if data table uses a substitution reader in [E · data_table.rs 332](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/data_table.rs#L332). It is different from a worksheet ListObject addressed by `Sales[Qty]`.

**Parallel work is conditional.** A finite engine budget gives a root slice 1,024 units at [E · recalc.rs 2152](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L2152). Unlimited work may use native parallel levels when [E · recalc.rs 2571](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L2571) permits them. Fences, previous waits, active work, iteration, observers and other eligibility checks constrain that choice. An observer can change the route. Compare silent and instrumented outputs, then inspect both. Ordering is part of semantics for effects, spill conflicts and some numeric histories.

**Reuse has several layers.** The spelling cache lasts for an unbound batch. The engine template cache can bypass compilation across batches. CalcFml's weak interner checks structural equality inside a hash bucket after lowering. Finally, supersession can carry forward independently validated results. A proof about hashing cannot justify skipping the bind, and proof of a valid bind cannot justify replaying a user call. See [E · recalc.rs 1471](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L1471), [E · recalc.rs 3533](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L3533), [F · eval/mod.rs 1103](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L1103) and [E · recalc.rs 2023](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L2023).

## 05 · Deferred execution findings

### F1 · High · A lifted operation disappears after a wait

**Reproduced at both layers.** Section 03 gives the workbook. With B3 a literal 5 the first answer is 100. With the equivalent chain it is 55, then 100. A second operator, `SUM(INDIRECT("B2:B3")+1)`, returns 11 late versus 12 ready. This rules out a multiplication-specific explanation. Both unlimited and one-evaluation engine budgets reproduce the difference. In release, `validated_result` is present on the initial 55.

For an isolated discriminator use the [gated reader pattern](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run/tests/retry.rs#L244). Compile a dynamic formula with A1 notation, return 5 in every cell except B3, and for B3 return `Missing(1)` with `pending_producer` true until the continuation requests it. Then make it 5. Both `B2:B3*10` and the INDIRECT variant returned **{50,5}** vertically on resume and **{50,50}** ready. I tested quanta 1 and unlimited. A statically known range in a workbook will normally be scheduled after its producers. The INDIRECT case establishes workbook reachability.

**Cause and containment.** [F · eval/run.rs 2885](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L2885) propagates only the unread identity. [F · eval/run.rs 1283](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L1283) can reuse a completed block result. [F · eval/cells.rs 255](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/cells.rs#L255) replaces an unread marker with the raw input. The cell marker alone cannot distinguish identity, multiplication, comparison or an error-producing operation. Retain the pending element's computation or stop before a demanded element is transformed. Preserve lazy unused elements and the special self-spill case. Never restart an effectful prefix indiscriminately. Test two pending cells, reversed readiness, errors, blank coercion, a scalar reduction and a preceding counted UDF.

### F2 · High · Function-valued MAP loses its child

**Reproduced through CalcFml.** With the same gated B3, `MAP({1;2},LAMBDA(x,x+B3))` returns a two-row array 6,7, ready or late. `LET(f,MAP,f({1;2},LAMBDA(x,x+B3)))` works ready. Late, debug asserts `complete` at [F · eval/run.rs 1822](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L1822). Release returns the **scalar 5**. The typed evaluator route is established. An end-to-end stored-file spelling reaching this path remains to be confirmed.

[F · eval/run.rs 3330](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L3330) routes a function-valued invocation through [F · eval/run.rs 1805](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L1805), which supplies temporary pending state and assumes unlimited quantum completes the call. A data wait can occur with unlimited CPU budget. Carry the child cursor through this invocation as the normal helper path does. Require identical array shape, callback occurrence order and error identity for direct and indirect calls with equivalent argument policies.

### F3 · High · Lifted WEEKNUM changes with the work budget

**Reproduced through the workbook engine.** Set a 1900 date environment. Use a dynamic A1 with stored text below and no other WEEKNUM formula. Compare two fresh engines.

```
0*SUM(WEEKNUM(45000,{1;1}))+0*SUM(_xlfn.SEQUENCE(2048))+WEEKNUM(45000,{99;99})
```

Unlimited produced anchor **11**. Repeated `WorkBudget::evaluations(1)` produced **#NUM!**. Both initial publications validated in release. The middle term puts a slice boundary between lifted calls. CalcFml alone needs no padding. With an initially known-empty `WeekState` and the middle term omitted, unlimited returned 11,11 and quantum 1 returned two #NUM! errors.

[F · eval/run.rs 69](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L69) documents the Excel-specific distinction between scalar and element history. [F · eval/run.rs 677](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L677) recreates `SharedWeek` each slice. [F · eval/run.rs 2590](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L2590) maintains separate element history. [E · recalc.rs 562](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L562) carries the pass state and [E · state.rs 285](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L285) restricts support. Persist the element state and history flags for the semantic evaluation. A slice boundary cannot be a reset event. The older TLA+ finding about the pass register was fixed separately. The measured inconsistency holds regardless of whether every Excel build agrees about invalid return type 99.

## 06 · Binding, entry and rewriting findings

### B1 · High · A 3-D sheet span aliases a different span

**Reproduced.** Put sheets A, B, C and F in that order. Set A1 on the first three sheets to 1, 2 and 3. On F put `SUM(A:C!$A$1)` in E5 and `SUM(B:C!$A$1)` in F5. Calculate from a fresh state.

| Route | E5 | F5 |
|---|---:|---:|
| Normal binding | 6 | **6** |
| `set_node_tracing(true)` before first bind | 6 | **5** |
| Distinct names Ja, Fe, Ma with corresponding spans and data | 6 | 5 |

[Microsoft's 3-D reference description](https://support.microsoft.com/en-us/excel/create-a-3-d-reference-to-the-same-cell-range-on-multiple-worksheets) agrees with the arithmetic control. [F · reference/template.rs 57](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/template.rs#L57) recognises the identifier just before `!` as a sheet name but treats the first endpoint beside `:` as a column. A at column E and B at column F both encode **−4**. [E · recalc.rs 3542](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L3542) trusts the shortcut once other binding proofs validate. Tracing bypasses this particular reuse. There is no need for a hash collision in [F · eval/mod.rs 1103](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L1103).

**Change to consider.** First abstain from fast reuse for ambiguous qualifier spans. Later emit a typed template from syntax with an ordered sheet selector and a separate relative axis. Test equal offsets, quoted qualifiers, insertion and reordering of the middle sheet, and edits to the endpoint present only in the first formula. Require equivalent dependency identities as well as equal answers.

### B2 · High · The current table disappears from the cache key

**Reproduced.** Two tables on F, Sales at A1:B2 and Returns at D1:E2, have headers Qty and Total. A2 = 7 and D2 = 19. Both B2 and E2 contain `SUM([Qty])`. E2 alone gives 19 with one reader of D2. With both formulas present the answers are **7 and 7**, and D2 has **zero readers**. Tracing leaves this failure in place.

[F · reference/structured.rs 319](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/structured.rs#L319) asks [E · read.rs 805](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/read.rs#L805) for the containing table. The resolution can yield absolute cells. [F · reference/template.rs 41](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/template.rs#L41) can call this spelling position-independent. [E · recalc.rs 3533](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L3533) keys the batch map by sheet, form and spelling. Its hit precedes the persistent template test. Guard **both** routes. Include table identity, structural version and the relevant row context, or rebind the selector at placement. Run the existing [table and 3-D case](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/tests/acceptance.rs#L4085) with two real tables, swap positions and edit the second quantity. A trace-only equivalence check misses this regression.

### R1 · High · A copy can change which workbook cells are read

**Reproduced.** With Ja, Fe and Ma as above and F!A1 = 99, copy F!C5 to F!C6. Both `relocate_formula` and `relocate_formula_losslessly` accepted the following changes.

| Source | Actual copied text | Control or consequence |
|---|---|---|
| `SUM(Ja:Ma!$A$1)` | `SUM($A$1)` | Evaluating the two texts separately on F gave 6 and 99. |
| `SUM('Ja:Ma'!$A$1)` | `SUM('Ja:Ma'!$A$1)` | Quoting preserved the same intended selector. |
| `SUM(Ja!$A$1)` | `SUM(Ja!$A$1)` | A single sheet survived. |
| `ROWS(A1.:.A4)` | `ROWS(A2:A5)` | The two-sided trim marker disappeared. This tests raw syntax, not all stored TRIMRANGE representations. |

The first A1→R1C1 conversion emitted `SUM(R1C1)`. [F · reference/transform.rs 1419](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/transform.rs#L1419) splits the qualifier from source text and rejects an unquoted colon. [F · reference/transform.rs 1207](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/transform.rs#L1207) renders the remaining shape. [E · structural.rs 175](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/structural.rs#L175) converts twice. [E · structural.rs 295](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/structural.rs#L295) compares normalisations that share the same loss. The protection needs an independent comparison of **bound reference identity before and after relocation**, with explicit allowed changes to relative coordinates. A safe refusal is preferable to authoring a different expression.

### R2 · High for entry · A qualified column can be read in the wrong notation

**Reproduced on the newer snapshot.** `entry_notation` chooses A1 for `SUM(C:C)` and `SUM(Data!A:A)`, but R1C1 for `SUM(Data!C:C)`. At E5 the R1C1 entry helper returns `SUM(Data!E:E)`. With Data!C1 = 7 and E1 = 99, direct stored A1 evaluation of the two spellings gives 7 and 99. The host's fallback at [entry.rs](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-host/src/entry.rs#L32) can use this conversion. The desktop entry route and Excel's exact entry/readback for this spelling were not run.

[F · eval/reading.rs 124](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/reading.rs#L124) exempts a pair of plain A1 identifiers. A qualified left operand has another tree shape. [F · eval/entry.rs 815](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/entry.rs#L815) compares **acceptance** only. Record the chosen notation, actual stored formula, bound coordinates and result. Also, `check_entry_in("=R1C1", R1C1)` accepted the parsed tree while `compile` with R1C1 rejected it as `Grammar(A1Reading)`. [F · eval/compile.rs 477](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/compile.rs#L477) runs the typed default gate. Thread the caller's explicit notation through that check. Keep the loaded path independent.

### R3 · High for add-in artifacts · UTF-16 spans are applied to UTF-8 text

**Reproduced through the entry and save helpers.** `literal_forced_calls` given `="é"&_xludf.SUM(2)` produced `="é"_xludf.&_xludf.SUM(2)`. Independently, `saved_forced_calls` given `="é"&_xludf._xludf.SUM(2)` produced `="é"._xludf.SUM(2)`. ASCII controls worked. A supplementary-plane character also displaced the prefix.

[F · syntax/lexer.rs 10](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/syntax/lexer.rs#L10) counts UTF-16 units. [F · eval/entry.rs 242](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/entry.rs#L242) and [F · eval/entry.rs 281](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/entry.rs#L281) use offsets on Rust strings. Use one offset domain and an explicit adapter, for example the UTF-16 edit pattern in [F · eval/legacy.rs 564](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/legacy.rs#L564). Test unmodified token preservation and the two directions **independently**, including multi-call inputs. The [save caller](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-doc/src/save/author.rs#L206) makes this relevant to XML fidelity. No actual workbook was saved.

## 07 · Incremental calculation findings

### G1 · High · Removing one reason for a dependency removes the other

**Reproduced in both profiles.** Start with a dynamic A1 whose file extent is its anchor. Use `IF(D1,{1;2;3},SUM(A2:A3))`, A2 = 5, A3 = 6 and D1 = 1. Make each edit using `prepare_edit`, `ModelRoot::apply` and `commit_edit`, then calculate the workbook.

| Step | What a fresh engine gives | Incremental observation |
|---|---|---|
| Open | #SPILL! | #SPILL! and A1 is a reader of A2. A2:A3 is both a static range and a spill obstruction watch. |
| D1 ← 0 | 11 | 11 validates. `dependents_at(A2)` is now empty. |
| A2 ← 8 | 14 | Debug trips the candidate-coverage assertion at [E · recalc.rs 1441](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L1441). Release retains **11**. This time `validated_result` is absent. |

[E · recalc.rs 8111](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L8111) adds the area beside the anchor even when the same area is already a placed prerequisite. [E · graph.rs 515](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/graph.rs#L515) stores membership as a set. [E · state.rs 1658](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L1658) removes the old dynamic set and inserts the new one. The required invariant for each node is **indexed = static ∪ dynamic**. After the change, a static reason still applies. [E · state.rs 1688](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L1688) should be audited symmetrically.

**Preferred repair.** Compute old and new unions before updating the reverse index, or count distinct reasons. Do not just add the edge back on this particular IF path. Test static-only, dynamic-only, overlap, partial rectangle overlap, two readers and equal geometric regions represented by different prerequisite kinds. Query the actual reverse index and compare it with a slow scan. Passing the calculation once did not detect the lost edge. Section 13 checks the small algebra behind this defect.

### G2 · High · Sheet completion can hide outstanding workbook demand

**Reproduced.** Set F!A1 = 1, F!B1 = `A1+1` and Data!A1 = `F!B1+1`. Calculate all, change F!A1 to 5, calculate only sheet F with `DirtyAndVolatile`.

- Data!A1 retains 3, is listed by `stale`, has `calculation_required_at = true` and has no valid claim. A scoped command leaving that cell untouched is legitimate.
- Both `needs_recalc` and `needs_recalc_for_state` are false. Explicit workbook `DirtyAndVolatile` still finds Data!A1 and changes it to 7.

The issue is the **work-available predicate**. [E · edit.rs 971](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/edit.rs#L971) and [E · edit.rs 1040](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/edit.rs#L1040) separate direct seeds from transitive requirements. [E · state.rs 954](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L954) does not examine the entire demanded set. The [host fast exit](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-host/src/recalc.rs#L182) makes a missed follow-up plausible. Keep the Excel UI's calculation-state emulation separate from the scheduler's “would a workbook command do work?” query. Compare both with a direct enumeration over the residual obligations and explicit exceptions.

### G3 · High for embedders · A table resize can leave a validated obsolete value

**Reproduced using the raw engine edit protocol.** Sales occupies A1:B3 with one header row. D1 = `ROWS(Sales)` gives 2. Submit only `WorkbookOp::SetTables` growing it to A1:B4, then run the ordinary workbook command. Incremental gives **2 with a valid claim**. A new engine on the same resulting root gives **3**.

[E · edit.rs 423](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/edit.rs#L423) accepts the operation. The existing compiled region can survive. The [host recognises table changes](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-host/src/command.rs#L1315) and [rebuilds](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-host/src/command.rs#L1416). This is a missing public precondition or engine response for other owners, not a demonstrated failure of that host path. Expose a typed rebuild requirement or own the invalidation below the host. Make the compensating rebuild preserve configuration (A3).

### G4 · High · A blank merged region fails to obstruct spill placement

**Reproduced and contrary to documented Excel behaviour.** Dynamic A1 = `{1;2}`, D1 = `SUM(A1#)`, blank merge A2:B2 in `Definitions::with_merges`. With and without the merge, A1 gives 1, D1 gives 3 and `spill(A1)` exists. [Microsoft's merged-cell rule](https://support.microsoft.com/en-us/excel/how-to-correct-a-spill-error) requires a blocked spill until the merge is removed.

[E · recalc.rs 8309](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L8309) and [E · recalc.rs 8332](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L8332) check other occupants without modelling this merge. [E · edit.rs 435](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/edit.rs#L435) handles the merge edit without the needed blocker transition. Include merged area occupancy in placement and in invalidation when a merge is created, removed or moved. Exercise both cold open and edit sequences. Keep separate evidence for ordinary tables, pivots, overlapping spills and the grid edge.

### G5 · Open Excel question · An unrelated observer of a cycle changes the answer

With iteration enabled, one sweep, max change 0.001, no file caches, A1 = `A1+C1` and C1 = `C1+1` produced (A1,C1) = **(1,1)**. Adding only B1 = `A1` produced **(0,1)**. Reproduced in both profiles. [E · recalc.rs 4695](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L4695) constructs SCC order. [E · recalc.rs 4776](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L4776) joins cyclic members via links in both directions. When a reader is interleaved, sorting the enlarged group can move A1 ahead of C1 although the two SCCs depend in one direction.

Do not assume that deleting a sink is semantics-preserving under Excel iteration. Capture cold open versus entry, sheet order, held seeds, calculation-chain history, one versus two sweeps and the result bits using the [P14 programme](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/architecture/EXCEL_CALC_PROBES.md). Then either preserve the SCC order or record a build-qualified quirk with a falsifying example for the more intuitive rule.

## 08 · Numbers, saved state and bit parity

### A positive control worth protecting

I ran the following loaded formulas in the release engine, Fast mode. The hex strings are the returned binary64 payloads, including the sign of zero. These are DNA Calc observations. The [project's cancellation research](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/research/sum-cancellation-2026-11-12.md) supplies the Excel context.

| Formula | Observed bits | What breaks a naïve rewrite |
|---|---|---|
| `=0.5-0.4-0.1` | `0000000000000000` | Root adjustment |
| `=(0.5-0.4-0.1)` | `bc80000000000000` | Grouping preserves the residual |
| `=(1+7*2^-52)-1` | `0000000000000000` | Below the threshold |
| `=(1+8*2^-52)-1` | `3ce0000000000000` | Boundary crossed |
| `=SUM(1+7*2^-52,-1)` | `0000000000000000` | Final numeric addition |
| `=SUM(1+7*2^-52,-1,0)` | `3cdc000000000000` | The trailing zero changes which addition is final |

[F · eval/compile.rs 1091](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/compile.rs#L1091) and [F · eval/compile.rs 2643](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/compile.rs#L2643) emit a guard, copies, synthetic negations and a check. [F · eval/run.rs 3825](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L3825) obtains the **left** operand's exponent information after coercion. [adjust_final_sum](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-func/src/lib.rs#L153) returns positive zero for a nonzero result when the left biased exponent exceeds the result's by at least 50, otherwise the original result. The compiler comment about the larger negation is misleading. Swapping operands or folding away parentheses is not justified by real-number algebra.

For Lean, first model the predicate on the two 11-bit exponent fields and the raw result word. Widen before subtraction. State exact preservation of both zero encodings, the 49/50 boundary and preservation outside the adjustment condition. Pass the already-rounded operation as an explicit input. Separately test which syntax positions emit the check and which coercions can refuse. That leaves the binary operation, decimal reader and each transcendental kernel with distinct obligations. Never count agreement with a rational identity as a last-bit pass.

### N1 · High · An isolated calculation for save can lose displayed precision

**Reproduced through public engine APIs, with a supplied format provider.** B1 = `1/3`, C1 = `B1*100`, B1 format `0.0`, C1 General. The provider supplies ordinary `CellFormatFacts` and uses the default rounding routine. Starting from the same dirty model, begin an isolated `PinnedCalculation` and run a live command with `UserView.settings.precision_as_displayed = true`.

| Route | B1 | C1 |
|---|---:|---:|
| Live, precision as displayed | 0.3 | 30 |
| Isolated pinned calculation, same model and format facts | 0.3333333333333333 | 33.33333333333333 |

[E · recalc.rs 728](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L728) consults the user view. [E · pinned.rs 25](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/pinned.rs#L25) takes facts, functions, RTD cut and references, with no equivalent settings argument. The [host live path](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-host/src/recalc.rs#L518) injects the view. The [isolated save path](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-host/src/save_calculation.rs#L139) records the flag for saving while starting this separate calculation if no live work is being awaited. This is a divergence between engine paths. I did not inspect a real saved XML cache or claim that every save takes this path.

**Change to consider.** Pin a calculation context containing precision policy alongside calendar, numeric target, compatibility version and externally supplied facts. Use the same effective context for live and isolated commands. Preserve the difference between a calculated save and an instruction to retain old file caches. Test both, including the existing explicit refusal for multi-cell results under this precision setting.

### N2 · High · Format-only changes can retain the old number

Starting from the live result above, edit only B1 with `SetFormat` (format ID 2) and supply a new facts provider exposing `0.00` there. Ordinary `DirtyAndVolatile` returned **0.3 and 30**, with B1 validated. `ForceAll` returned **0.33 and 33**. This is a raw engine test using controlled providers. The host's complete sequence of UI invalidations and Excel's exact recalc timing remain unmeasured.

[E · recalc.rs 8123](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L8123) consults output rounding after formula evaluation. [E · edit.rs 419](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/edit.rs#L419) and [E · state.rs 1595](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L1595) do not in this sequence establish the output-format dependency needed by B1. Stamp the producer's effective number format when the policy consumes it and invalidate dependents when the rounded value can change. An unconditional display-style dependency would make unrelated colour edits unnecessarily expensive.

## 09 · Contracts, diagnostics and resource risks

### Reproduced boundary conditions

| ID | Observation | Implication and a discriminating test |
|---|---|---|
| **A1 · Snapshot identity** | Two roots have equal revision, sheet and cell IDs. Both contain B1 = `A1+1`. A1 is 1 in R, 9 in S. Begin on R, step on S and finish on R. B1 is **10 and validates for R**, versus 2 for the consistent call. | This deliberately violates owner discipline. No normal host mix-up is established. [E · recalc.rs 2140](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L2140), [E · recalc.rs 3160](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L3160) and [E · contract.rs 1431](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/contract.rs#L1431) cannot distinguish these roots. Pin a calculation-relevant root token, including sibling branches, or bind the borrowed snapshot to the work object. Retain legitimate presentation-only successors. |
| **A2 · Trace completeness** | With traced `=1*2` and `NodeRecorder::with_limit(1)`, the first literal has a value. The multiplication and second literal report no value. `truncated` is false. | [F · eval/mod.rs 1481](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L1481) stops delivery before [F · eval/mod.rs 1467](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L1467) can set the flag. The [finish logic](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/mod.rs#L1440) infers “skipped”. Signal attempted overflow explicitly. Distinguish skipped, omitted by limit, pending and refused before trusting a trace checker. |
| **A3 · Reconfiguration** | Set four threads, then call `rebuilt` on the same root. The new state reports **one**. | [E · state.rs 1413](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L1413) selectively carries settings, unlike [E · state.rs 711](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L711). Review tracing, parallel thresholds and closure limit as well. Define which settings survive, which reset and why. Test the table-rebuild host path. |
| **A4 · RTD order** | Raw `admit` accepts updates (lease 1, seq 7), (2,1), retire 2, then (1,8). The older lease becomes current. | The [existing RTD model](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/research/state-models/E3-suspension/README.md) identifies this order as excluded by current owners. This is **not evidence of a product bug**. Document one-live-lease admission or retain a high-water mark if the SDK must tolerate out-of-order owners. |

**Related add-in test to run.** In a separate sequence, replace lease 1 with 2 and retire **1**, leaving the new entry alive. [F · rtd.rs 462](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/rtd.rs#L462) covers that ledger result. The [host retirement route](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-host/src/recalc.rs#L643) and [E · state.rs 782](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/state.rs#L782) should be checked against the projection used in [E · contract.rs 1458](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/contract.rs#L1458). Replay a settled, non-provisional reader and inspect both the ledger and the engine's effective pair. The risk is invalidating the new lease with the retired pair. Verify the owner's allowed order before promoting it to a defect.

### Static concerns, kept separate from observed faults

| Code | Exposure | Smallest useful intervention |
|---|---|---|
| [F · eval/lift.rs 12](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/lift.rs#L12), [F · eval/run.rs 2759](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L2759), [F · eval/run.rs 3257](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L3257) | Lifting takes independent maxima. Shapes 262,144×1 and 1×16,384 imply 2³² output elements. The product is outside 32-bit `usize` and impractical even on x64. I did not allocate this array. | Preflight checked cells and bytes against target and configured limits. Return a typed resource refusal. Test shape arithmetic alone, including a zero-sized or already rejected input. |
| [E · recalc.rs 3902](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L3902), [E · recalc.rs 4511](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L4511), [E · recalc.rs 4635](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L4635) | The edge limit counts compressed groups. A cycle can lead to expansion of a shared-range closure into individual edges. A disconnected ring may change memory use for the rest of the workbook. | Extend the [shared range test](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/tests/acceptance.rs#L8342) with one isolated self-loop and a deliberately small budget. Count expanded edges before allocation or retain group vertices through SCC discovery. |
| [E · edit.rs 546](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/edit.rs#L546), [E · spill.rs 176](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/spill.rs#L176) | Array edits can enumerate the old and new children even on sparse sheets. | Compare indexed queries of the two rectangles beside an anchor with an exhaustive small-grid oracle. Prove the rectangles are disjoint and cover precisely the old or new area minus its anchor. |
| [E · graph.rs 249](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/graph.rs#L249), [E · graph.rs 532](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/graph.rs#L532) | The “two blocks down” rationale misses the largest fallback. A whole column meets four blocks of height 262,144. The insertion loops visit all four. | Correct the claim. Prove every contained point's block is visited and at most four blocks total for this grid. No missing lookup established here. |
| [E · recalc.rs 2023](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L2023), [E · recalc.rs 2571](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L2571), [E · recalc.rs 2782](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/recalc.rs#L2782) | A successor may already contain staged work when a native level runs. A matching number could conceal a repeated evaluation. | Compare a pure carried scalar under serial and parallel execution. Check producing invocation and reuse events in addition to value. Hold effects behind fences. |

**Maintenance priority.** Keep the existing evaluator. Extract small, pure decisions from high-change execution code only when touching it for a real fix. Good boundaries are template eligibility, edge-set replacement, shape-budget admission, qualification of a read and save-context projection. A large module split before these contracts exist would move the same ambiguity to new files.

## 10 · Where Lean adds value

### What to borrow from Wiesław Šoltés

The [linked post](https://x.com/wieslawsoltes/status/2134390204299665528), checked through the [same status ID on a public mirror](https://www.teapaw.org/wieslawsoltes/status/2134390204299665528), reports quantified laws linked to 3,690 branching methods. The useful detail is in [Svg.Skia PR 619](https://github.com/wieslawsoltes/Svg.Skia/pull/619). Its authors classify 467 specification statements on a separate implementation axis. Of these, 217 were treated as implemented, 60 as browser-compatible deviations and 190 as outside the selected libraries. An implementation review overturned some earlier judgements and led to 12 issues. Some models use exact rationals or proxies. These are project-reported figures.

The lesson for DNA Calc is that **a theorem can be true while the software claim attached to it is false**. An Excel quirk can also be the right implementation choice when a cleaner mathematical rule is false of the target. Record the public documentation, Excel observations and their scope separately. Treat deliberate compatibility with a measured quirk as an explicit decision, including where an apparently equivalent transformation is forbidden.

[LeanTesting](https://github.com/wieslawsoltes/LeanTesting) offers a useful division of labour. A model produces audited law metadata and replay vectors. Ordinary tests consume data. An optional line-oriented process compares more generated inputs. Borrow that pattern for Rust. A method-count target or a .NET dependency in either product crate would add little here.

### Use the state machines DNA Calc already has

The [state-model experiment](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/research/state-models/README.md) records 67 engine promises with individual mutation checks and earlier bugs found with bounded TLA+ exploration. The models target an older commit, `aecb8559e`. Their limits point directly to useful additions.

| Existing work | Assumption exposed by the review | Complementary Lean or replay task |
|---|---|---|
| [E1 · recalculation](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/research/state-models/E1-recalculation/README.md) | A model can close over all pending readers while the engine keeps direct seeds and transitive demand separately. Scope and pre-staged successors matter. | Prove conservation of obligations across publication on a finite DAG. Replay G1/G2, a supersession with a reused node and a partially published prefix. |
| [E2 · cycles](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/research/state-models/E2-circular/README.md) | One component does not exercise the ordering of two components with a one-way edge and a sink. | Parameterise the sweep relation by a declared order and seed. Prove the policy executed that order. Use Excel evidence to choose it. |
| [E3 · suspension](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/research/state-models/E3-suspension/README.md) | Stack depth and effect count can survive while an element's pending operation or a helper child disappears. | Add typed slots, residual operations, element state and occurrence paths. Compare F1–F3 at every cut, including values, not just progress. |
| [E4 · plans](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/research/state-models/E4-plan-cache/README.md) | Interner collisions were modelled. The pre-bind key can itself be semantically wrong. A single cell on a sheet cannot expose two containing tables. | Model two placements on one sheet and unquoted 3-D endpoints. Generate equal-key pairs, then compare against independent fresh bindings and edits. |

Keep TLA+ for ordering and finite interleavings. Use Lean for data-dependent identities, unbounded induction over pure lists or finite edit sequences, bit-level case splits, and checkers for traces that Rust actually emits. Use ordinary Rust property and differential tests for the high-volume search. The three methods have different failure modes.

## 11 · A small formalisation programme

### First three proof boundaries

| Pilot | Contract and preconditions | Falsifier and exit test |
|---|---|---|
| **1 · Reverse edges** | Fix the current node generation. For every reader and canonical prerequisite, membership equals the disjunction of all current reasons. Replacing dynamic reasons preserves static membership. | The existing remove-then-insert abstraction fails on (static=true, old=true, new=false). Section 13 proves a replacement law. Require G1 to pass in release and debug and the reverse scan to agree after every edit. |
| **2 · Deferred values** | For stable deterministic input and a pure operator, resolving individually deferred elements commutes with mapping the operator. Restrict to demanded elements. Preserve array dimensions, flags and error tags. | Replacing a computation by its source cell yields 55. Section 13 proves the pure list law. Require gated and workbook replay, including the initial cold pass and a second pass. Keep effectful calls out until the transcript model exists. |
| **3 · Plan reuse** | Given a generation of sheet order, names, tables and providers, a successful shortcut must have the same placed meaning and watch set as independent compilation at the target. Abstention is legal. | B1 and B2 fail in different caches. Generate at least two anchors, two tables, names resembling columns, quoted names and opposite insertion orders. Compare areas and invalidation after changing each candidate precedent. |

**An executable core specification.** Give each model only the facts it consumes. Use opaque stable identifiers for workbook incarnation, sheet, table and callable generation. Use bounded axes with absolute or relative intent, reference selectors and explicit error outcomes. For a small pure graph, evaluate a dirty target against immutable input and predecessor values. Model the kernel as a parameter. Initially restrict the graph theorem to deterministic acyclic cells, no imported or boundary caches, full scope, fixed inputs and numeric mode, no effects or spill conflicts. Its statement is “for every target the incremental tagged result equals a fresh calculation on the same root”. Later add one qualification at a time.

**Why these assumptions matter.** A paused computation can observe a different live feed if the cut moves. Iteration can depend on prior caches. VBA can intentionally observe an earlier value. A nondeterministic provider cannot be freely repeated. For those cases, compare an ordered trace under a pinned service transcript, or check that the trace belongs to an explicitly permitted set. A blanket incremental-equals-rebuild theorem would hide real Excel behaviours.

### A worked bit-level check

The second Lean block models the cancellation guard in terms of raw 64-bit words. It uses the biased exponent exactly as stored, including subnormals. Magnitude ignores only the sign for the zero test. The three theorems establish preservation of signed zero, preservation below the threshold, and idempotence with the same left operand. They say nothing about how addition rounded or how a formula was compiled.

I evaluated the 13×13 Cartesian product in Lean and passed the same 13 finite words through the public Rust `calc_fml::adjust_final_sum` re-export with `f64::from_bits` and `to_bits` in release. **169 of 169 pairs matched exactly.** The comparison used full integer words. Cases include both zeros, subnormal and normal boundaries, negative residuals, the 49/50 gap, adjacent binades and the maximum finite number. These 169 matches are model-versus-Rust evidence only. The six worksheet controls in section 08 additionally test where the evaluator chooses to apply the policy.

For deeper arithmetic work, [Lean 4.33 introduced a logical floating-point model](https://lean-lang.org/doc/reference/latest/releases/v4.33.0/). The experiment here works on the installed 4.29.1 using `BitVec`. A later upgrade would still need an explicit model for Excel's decimal input, sign-of-zero handling, subnormals, intermediate rounding, root adjustment and target-specific algorithms. Use the [last-bit guide](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/research/last-bit-guide.md) and [fuzz playbook](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/research/fuzz-playbook.md) to hold out new Excel cases. Machine-checked equivalence to a guessed algorithm cannot identify Excel's algorithm.

### Next candidates, in order of independence

1. **Text edits and grid geometry.** For valid token boundaries, UTF-16 splicing leaves all untouched tokens invariant. For representable references and a fixed catalog, notation conversion preserves denotation and trim flags. Prove block coverage and spill rectangle decomposition. Invalid edits must give the specified reference error or refusal.
2. **Lazy evaluation and coercion.** Model just literals, errors, one reference, one unary lift, IF and LET. Preserve “branch not demanded”, omitted versus blank, reference versus value and effect order. A stack machine is a second model only of that tiny fragment. It must never become a product evaluator.
3. **Publication checks.** Given a trace, verify admission precedes installation, the destination and generation agree, every strict blank has an absence basis, shape and ownership move together, and no imported cache silently gains evaluated provenance. Prove the checker sound for the declared projection. Separately test the exporter for completeness.
4. **Add-in protocols.** Model one invocation with an occurrence path, one wait, one authorised re-evaluation and a delayed completion. Test stale, duplicate and conflicting returns, retirement, cancellation and a second lease. Prove at-most-once effects *per semantic occurrence* and no result from a revoked token. A new authorised invocation may legitimately call again.
5. **Extraction only where useful.** [Aeneas](https://github.com/AeneasVerif/aeneas) offers a Lean backend for a subset of Rust. Try it later on a stable pure decision with small dependencies, compare the translated semantics with the independent spec and record any external models. Start with membership or shape arithmetic. Avoid the borrower-heavy evaluator, provider objects and scheduler until this gains demonstrable assurance.

## 12 · Adoption without changes to the shipped engine

### Separate five claims for every behaviour

| Field | Evidence required | Example for F1 today |
|---|---|---|
| Target | Documented rule, versioned observation, chosen DNA policy or unresolved hypothesis | Deterministic wait should preserve arithmetic. No fresh Excel execution. |
| Formal statement | Explicit domain, theorem, trusted dependencies, negative control | `lift_ok` for pure lists, `lostOp` for the counterexample. |
| Rust behaviour | Exact revision, features, profile, route, case and observation | First cold pass 55, next pass 100. Public APIs in both layers. |
| Connection | Manual argument, replay, checked trace, extracted code or proved refinement | A matching counterexample and independent replay. No Rust refinement. |
| Disposition | Conforms for cases, disagrees, intentionally qualified, out of scope or stale | Disagrees. Preserve as a failing regression until corrected. |

### Minimal plumbing

**Now.** Keep a separate scratch or research package with a pinned Lean toolchain and no product dependency. The experiments in this report ran through standard input. No Cargo feature, build script, source annotation, agent hook, repository file or CI gate was added. If adopted, a small optional Lake package beside the existing state-model research is enough. Use stable behaviour IDs and symbol names, reviewed commit and a fingerprint of the relevant source. A changed fingerprint reopens review. It is not a proof of correspondence.

**Replay.** Extend existing acceptance and verdict routes after approval to change code. Start with data-only fixtures usable in native and browser tests. Emit a versioned side record referencing the existing capture and evaluation record IDs. Keep the [canonical verdict](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/tools/calc-verdict/src/lib.rs) as the authority for Excel matches. A Rust/Lean check can fail independently of that verdict. Do not regenerate Excel goldens from Lean. Do not send private workbooks to an external service.

| Minimal record | Fields worth keeping |
|---|---|
| Identity and assumptions | Law ID, model hash, Rust SHA, target and features, workbook incarnation and revision, input cut, scope, seed, date system, compatibility version, precision and numeric policy. |
| Test input | Ordered operations, typed versus loaded text, formula role, anchor, sheet order, tables, service transcript, work budgets, expected waits and any forced error. |
| Observations | Cell and occurrence IDs, read policy and purpose, coordinates and absence, shape, type, exact hex bits or error code, provider version, effect order, provenance, freshness and trace completeness. |
| Verdict | Independent expected and actual records, first divergent step, minimised witness, Excel capture reference if present, unsupported assumptions and model status. |

For example, F1 should identify a cold dynamic formula, the B3 producer chain, a one-evaluation budget and an empty service transcript. The expected first result is `4059000000000000` (100). The observed first result is `404b800000000000` (55). Save the second result and the validation flag. A harness comparing only final stable values would lose the example.

**Explore.** Use the optional model process to enumerate small grids and edit scripts. Vary cold/warm, paired/isolated, traced/silent, finite/unlimited, incremental/fresh, direct/function-valued, live/save, server/browser and permitted thread counts. Shrink the first mismatch by deleting operations, shrinking rectangles and reducing formulas **while preserving the wait, shared key or overlap that triggered it**. Formula minimisation that changes the route is a failed reduction. Replay the smallest case through the production route. Only the Excel-specific disputes need a new oracle run.

**Guard against vacuity.** Give each promise a known-bad mutation. Erase the residual operator, clear a static edge, drop the first sheet, force a branch, admit a stale token or replace a negative zero by a positive one. Require the model or replay to reject that mutation. Use [Lean's axiom audit](https://lean-lang.org/doc/reference/latest/ValidatingProofs/) on each named theorem, reject `sorryAx`, record the actual dependency list and review imported axioms. Distinguish kernel proofs from compiled `#eval`, bounded enumeration and native decision procedures.

**When to promote.** The first milestone is a reproducible failing Rust case, a reviewed law with a falsifier, and a passing control in each of the first three families. Keep the checks advisory until they have caught drift through real edits. Later make only stable public contracts blocking in the project's normal local checks. Hold broad proof-count targets, product runtime checking and all-crate extraction. The useful measure is the number of claims with discriminating evidence, separately reporting unsupported cases and unresolved discrepancies.

### Existing test sites to extend

| Need | Starting point |
|---|---|
| Pending versus ready, effect accounting | [CalcFml retry driver](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run/tests/retry.rs#L244), [workbook wait observer](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/tests/acceptance.rs#L3596) |
| Entry, copy, table and span | [Notation fixture judge](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/entry.rs#L815), [reference transformations](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/reference/transform.rs#L2077), [tables and 3-D](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/tests/acceptance.rs#L4085) |
| Spill growth, graph and demand | [Spill scenarios](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/tests/acceptance.rs#L3795), [scope](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/tests/acceptance.rs#L5474), [growth/shrink](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/tests/acceptance.rs#L5598), [bounded integer model](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/tests/acceptance.rs#L5688) |
| Provenance and callbacks | [Fault injection](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/tests/acceptance.rs#L2960), [cache ancestry](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/tests/acceptance.rs#L5949), [observation fences](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/tests/acceptance.rs#L6726), [async returns](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-engine/src/external.rs#L142) |
| Bits and settings | [Formula edge numbers](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/tests/numbers_at_the_edges.rs), [precision automation](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-host/tests/automation.rs#L19561), [cancellation tests](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/compile.rs#L3251) |

## 13 · Checked Lean experiments

Both blocks were checked as separate inputs with **Lean 4.29.1** (`f72c35b3f637c8c6571d353742168ab66cc22c00`), with standard prelude only. To repeat, pipe the contents of either block as UTF-8 to `lean +leanprover/lean4:v4.29.1 --stdin`. The blocks are review exhibits. They make no changes to DNA Calc.

### Reasons, deferred operations and a bad key

The index result is pointwise for arbitrary key types. It assumes a correctly indexed starting union, fixed static reasons and a replacement of dynamic reasons. The lift result quantifies over arbitrary element types, stable suppliers and pure unary operations. `alias3D` proves only the reduced bad-key example. It does not purport to verify the tokenizer. The axiom prints reported only `propext` for `lift_ok` and none for the other five statements in this block.

```lean
namespace DnaReview

-- One (reader, prerequisite) membership bit in a set-valued index.
def removeThenAdd (index oldD newD : Bool) : Bool :=
  (index && !oldD) || newD

def replaceReason (index staticR oldD newD : Bool) : Bool :=
  (index && !(oldD && !staticR)) || newD

theorem lostEdge :
    removeThenAdd (true || true) true false ≠ (true || false) := by decide

theorem replace_ok (i s d d' : Bool) (h : i = (s || d)) :
    replaceReason i s d d' = (s || d') := by
  subst i
  cases s <;> cases d <;> cases d' <;> rfl

-- All keys in an arbitrary universe, including overlap and unchanged reasons.
theorem index_ok {K : Type} (i s d d' : K → Bool)
    (h : ∀ k, i k = (s k || d k)) :
    ∀ k, replaceReason (i k) (s k) (d k) (d' k) = (s k || d' k) := by
  intro k
  exact replace_ok _ _ _ _ (h k)

-- A pure residual operation may inspect the whole tagged value.
inductive Slot (α : Type) where
  | done (v : α)
  | wait (key : Nat) (resume : α → α)

def supply {α : Type} (ρ : Nat → α) : Slot α → α
  | .done v => v
  | .wait k cont => cont (ρ k)

def liftOp {α : Type} (op : α → α) : Slot α → Slot α
  | .done v => .done (op v)
  | .wait k cont => .wait k (op ∘ cont)

theorem lift_ok {α : Type} (op : α → α) (ρ : Nat → α) (xs : List (Slot α)) :
    (xs.map (liftOp op)).map (supply ρ) = (xs.map (supply ρ)).map op := by
  induction xs with
  | nil => rfl
  | cons x xs ih => cases x <;> simp [liftOp, supply, ih]

def forgetOp (op : Nat → Nat) : Slot Nat → Slot Nat
  | .done v => .done (op v)
  | .wait k _ => .wait k id

def pair : List (Slot Nat) := [.done 5, .wait 3 id]

theorem lostOp :
    ((pair.map (forgetOp (· * 10))).map (supply (fun _ => 5))).sum = 55 ∧
    ((pair.map (liftOp (· * 10))).map (supply (fun _ => 5))).sum = 100 := by
  decide

-- The first endpoint is an identifier, even if spelled like a column.
def weakKey (first anchor : Int) := first - anchor
theorem alias3D : weakKey 1 5 = weakKey 2 6 ∧ (1 : Int) ≠ 2 := by decide

#print axioms lostEdge
#print axioms replace_ok
#print axioms index_ok
#print axioms lift_ok
#print axioms lostOp
#print axioms alias3D
end DnaReview
```

### Binary64 guard

The three axiom reports listed only `propext`. The output of `#eval` is a vector for comparison and carries no theorem status. For the Rust replay the outer loop is over the left word and the inner loop over the result word, in the order below. Both arguments are converted from raw bits before calling `adjust_final_sum`. Preserve the output as an unsigned 64-bit integer or hex rather than passing it through a JSON floating-point number.

```lean
namespace DnaBits

abbrev Word := BitVec 64
def expField (x : Word) : Nat := (x.toNat / 2^52) % 2048
def zeroMag (x : Word) : Prop := x.toNat % 2^63 = 0
instance (x : Word) : Decidable (zeroMag x) := inferInstanceAs (Decidable (_ = (0 : Nat)))

def adjust (left result : Word) : Word :=
  if zeroMag result then result
  else if expField result + 50 ≤ expField left then 0 else result

theorem keep_zero (l r : Word) (h : zeroMag r) : adjust l r = r := by
  simp [adjust, h]

theorem keep_small_gap (l r : Word) (h : expField l < expField r + 50) :
    adjust l r = r := by
  simp [adjust, Nat.not_le.mpr h]

theorem stable (l r : Word) : adjust l (adjust l r) = adjust l r := by
  by_cases z : zeroMag r
  · rw [keep_zero l r z, keep_zero l r z]
  by_cases h : expField r + 50 ≤ expField l
  · have e : adjust l r = 0 := by simp [adjust, z, h]
    rw [e]
    exact keep_zero _ _ (by decide)
  · have e : adjust l r = r := by simp [adjust, z, h]
    rw [e, e]

#print axioms keep_zero
#print axioms keep_small_gap
#print axioms stable

def inputs : List Word :=
  [0, 0x8000000000000000, 1, 0x000fffffffffffff, 0x0010000000000000,
   0x3cd0000000000000, 0x3cdc000000000000, 0x3ce0000000000000,
   0xbc80000000000000, 0x3ff0000000000000, 0x4000000000000000,
   0xbff0000000000000, 0x7fefffffffffffff]

#eval inputs.flatMap fun l => inputs.map fun r => (adjust l r).toNat
end DnaBits
```

## 14 · Evidence and revision notes

### What I inspected and ran

- **Primary pin.** [d1a8e99ee](https://github.com/DnaCalc/DnaCalc/commit/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d), the locally available `origin/master` when the review started, 34 commits ahead of the checked-out [040e952ae](https://github.com/DnaCalc/DnaCalc/commit/040e952ae8c856f4423514a4e0114a78e96e25c5). All code links use the primary pin. The path on this machine is `C:\Work\DnaCalc\DnaCalc\crates`.
- **Drift check.** GitHub's [comparison to d0116aa10](https://github.com/DnaCalc/DnaCalc/compare/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d...d0116aa10bdfa31718df3a79e562f234ebfb18ec) at inspection time had only one further file change inside these two crates. It removed a 15-line database-field admission branch at [F · eval/run.rs 1717](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/crates/calc-fml/src/eval/run.rs#L1717). I compared that source. I did not build the remote tip or assume adjacent dependencies were unchanged.
- **Method.** I reviewed the contracts, architecture and research materials and traced selected high-risk paths through implementations and tests. I ran the crate suites and disposable public-API drivers against unmodified builds. I did not change repository code, create issues, update baselines or run a full workspace sweep. Temporary snapshots and build outputs were separate from the product checkout. For an initial checkout test, two verdict writers attempted to use the checkout's own `target` and hit a filesystem permission error. The complete run on an isolated export of the same commit succeeded.
- **Reproduction environment.** Windows x86-64 MSVC, Rust 1.94.1, default crate features. Use a clean export of the pin. The relevant commands are `cargo test --offline --locked -p calc-fml -p calc-engine` and the same with `--release`. Offline assumes the locked dependencies are cached. The disposable probes used the public APIs against the resulting libraries. The conditions and outputs above let individual cases be turned into regressions without installing a new runner.

| Snapshot and profile | Existing suite outcome | Additional evidence |
|---|---|---|
| Local 040e952ae · debug | 399 passed, 1 ignored | Repeated the principal array wait, budget, 3-D, table, copy, demand, spill, iteration, root and precision probes. The notation change in R2 belongs to the newer source. |
| Primary d1a8e99ee · debug | Passed, process exit 0 | G1 and F2 trigger debug assertions in separate probes. |
| Primary d1a8e99ee · release | 402 passed, 1 ignored | Engine unit 35, acceptance 79. Formula unit 142, acceptance 126, numeric edges 16. Four doc tests. The ignored case measures name-edit cost. |
| Lean 4.29.1 | Nine named statements checked | Two independent input blocks, axiom audit, one 169-pair differential comparison. |

### How to interpret the evidence

For engine cases I used fresh `ModelRoot::with_definitions` snapshots, authored revision 1, explicit ordered sheet entries, `FormulaText` in file form without a leading equals sign, `CellInput::Number` for literals, `ArrayFormula::new(GridArea::cell(anchor), ArrayKind::Dynamic { collapsed: false })` where specified, Fast mode, `Unobserved` and the default serial path unless stated otherwise. Drive `step` until complete and call `finish`. Read both `result` and `validated_result`. A scope test must preserve the scope, and an incremental test must reuse the engine. An internal fixture's formula text is not necessarily what a user would type. The stored SEQUENCE spelling in F3 is deliberate.

The tests do not establish parity across the Excel corpus, desktop UI, native provider implementations, deployed browsers or other numeric targets. No pass rate for Excel is inferred. A released file cache can be intentionally retained under a named policy. It is never a successful fresh evaluation. The distinction is central to the [project verdict format](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/tools/calc-verdict/src/lib.rs), the [recalculation probes](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/architecture/EXCEL_CALC_PROBES.md) and the [suspension observations](https://github.com/DnaCalc/DnaCalc/blob/d1a8e99ee45b1ca94eaf1acfd30144df83a51b9d/docs/architecture/EVALUATOR_SUSPENSION.md). Microsoft's [recalculation overview](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation) is useful background on dirty dependencies and callback ordering. Each Excel-specific unknown above still needs its own controlled capture.

**Recommendation.** Start with G1, F1 and B1/B2 as paired failing and control fixtures. The first already has a short algebraic explanation, the second exposes a validated wrong number, and the third forces the formal model to account for workbook context. Keep these contracts small enough to survive a rewrite of the scheduler or evaluator.

---

## 15 · A compiler hiding in a recalculator

**Research and design extension · 22 December 2026** · [Source snapshot a8d4dd30](https://github.com/DnaCalc/DnaCalc/tree/a8d4dd30e11470b7ce1e4c491b0c647855ae3644)

Consider a loan book. Ten thousand rows share a discounting formula. The dates differ, many rates repeat, a curve refreshes every minute and a trader tries twenty shocks to the curve. On each keystroke, which parts of Excel's job must be done again?

That question has at least five answers. Tokenisation and choice of operator can survive every shock. A binding to the Rates table can survive changes of its contents but expire on a rename. A compiled search over the curve can survive the data, an index of the curve survives fewer changes, and the price of a particular loan survives fewer still. The fact that two prices display as 100.00 tells us almost nothing about any of these lifetimes.

**Use partial evaluation as the organising principle for generating executable work. Use reification to make the remaining work inspectable. Use incremental computation to maintain the justification for reusing work after change.** The three fit together. None implies the other two.

My strongest recommendation is to give a residual program two outputs. It computes a result. As it executes, it also establishes which observations entitle this owner to publish that result. A plan can circulate much more widely than that entitlement. A result with incomplete evidence must never acquire authority by passing through a cache.

### A worked distinction

Take `B7/SUM(B$1:B$10000)` and its copies down column C.

| What can be shared | What remains different | Smallest decisive test |
|---|---|---|
| The instruction for division and the two address recipes | The origin and therefore the numerator | Move one copy to another sheet |
| A compact relation between the B producers and C readers | Membership, exclusions, waits and order for a specific consumer | Place one reader inside the producer range |
| One evaluation of the denominator | The identity and state of the ordered inputs | Edit a producer between calculations |
| Evidence of the denominator reads at one consistent point | The owner to whom the evidence applies | Replace a previously blank input or change a spill footprint |
| A compiled response to a class of edits | The actual dirty set and effects of this edit | Request forced calculation with no changed values |

All five are plausible optimisations of the same expression. A high hit rate on the first two can coexist with quadratic work on the third and fourth. Section 21 measures this distinction. Section 22 applies it to what-if tables.

### The scope of the research

This is a selective history of mechanisms that change a design decision here. It follows the direct partial-evaluation lineage, the spreadsheet implementation lineage and the independently developed ideas that explain how to maintain computations over time. Shared vocabulary does not imply that one paper descended directly from another. The linked texts and section references identify where to start reading. For recent publications with only abstracts or previews available, I use the advertised mechanism only. Performance results on other languages are no forecast for this engine.

## 16 · From partial evaluation to a compiler architecture

### The central equation and its limits

Write `I(P,x)` for interpreting program P on input x. Let `S(f,a)` produce a residual program by fixing the first argument of f to a. For the pure, terminating first-order case we want

```text
run(S(f,a), b) = f(a,b)
```

The interest is in changing *how* the right-hand side runs. Returning the closure `fun b => f(a,b)` satisfies the equation and might remove no interpretive overhead. Memoising `f(a,b)` stores one result and tells us nothing about another b. Specialising rewrites the computation using a, often removing repeated choices about syntax, data layout, addressing, types or control. In Excel the equality eventually needs a richer interpretation than equality of numbers.

For an interpreter written in the specialiser's language, with appropriate encodings of code and data, the classical projections are

| Fix these inputs | Residual object | Useful DNA Calc reading |
|---|---|---|
| `S(I,P)` | A program for P | Stop decoding the same expression, function protocol and address form for every cell |
| `S(S,I)` | A compiler, taking P to the object above | Factor out the recurring decisions about how to specialise each interpreter operation |
| `S(S,S)` | A compiler generator, taking I to such a compiler | Ask which interpreter conventions are reusable across formula dialects and target backends |

These are equations about program representations, subject to successful specialisation, compatible languages and staging. They do not promise small output, termination of S, or fast object code. The first projection is directly relevant. A hand-written generator for common instructions can embody the second projection's result. Self-applying a specialiser to Rust or trying to generate the entire spreadsheet system would add risk without answering the interesting questions.

### 1960s to 1980s · How the projections became engineering

The historical account in [Sestoft and Søndergaard, *The Genesis of Mix*](https://raspi.itu.dk/~sestoft/papers/sestoft-sondergaard-pepm2024-final.pdf), especially §§1–3 and the historical notes, connects earlier work on evaluating with incomplete information to [Futamura's 1971 formulation](https://fi.ftmr.info/PE-Museum/PE-Original-English1971.pdf). The first two projections are in the 1971 line of work. The third occurs in a 1973 internal report. An especially useful precedent is the 1976 work of Beckman and colleagues on writing a compiler generator directly. The desired product and the route used to derive it are separate choices.

At DIKU the practical obstacle was that a specialiser, when fed itself, must retain enough knowledge about its own control flow and data to produce useful code. If a known program counter and an unknown runtime environment collapse into one unknown interpreter state, specialisation stalls. If recursion on every changing argument is pursued, it may never finish. Mix's achievement was to make those decisions explicit enough for self-application. The early manual annotations, subsequent variable and expression analysis, and later decisions about which calls to unfold were distinct steps. See the [1985 compiler-generator paper](https://doi.org/10.1007/3-540-15976-2_6), the [1989 Mix paper](https://doi.org/10.1007/BF01806312) and the 2024 retrospective for the sequence.

The reusable design is a pipeline. Simplify the source language first. Analyse when each quantity becomes known. Annotate operations with decisions to execute or to emit. Specialise with a table of already requested residual functions. Clean up administrative bindings and jumps. There is a strong practical reason for the separation. A binding-time error can be diagnosed with a small fact such as “the name resolver depends on workbook scope” before a wrong numerical result is ever produced.

[The 1993 Jones, Gomard and Sestoft book](https://raspi.itu.dk/people/sestoft/pebook/jonesgomardsestoft-letter.pdf), especially its treatments of flowcharts, binding-time analysis, compiler generation and termination, is the best sustained introduction. Read it with the following tiny interpreter in mind.

```text
dispatch(pc, slots, origin, reads)
  decode instruction at pc
  choose argument protocol
  resolve address recipe at origin
  ask for value, possibly wait
  apply primitive and continue
```

Given a fixed plan, `pc` identifies a known instruction even when every number in `slots` is unknown. Residualise the ask, its continuation and the primitive. Select the argument protocol once where the catalogue really fixes it. Retain the origin parameter. If the interpreter stores everything in one opaque state value and every handler can mutate all of it, the specialiser cannot make that distinction. Designing the evaluator for good specialisation starts with separating its inputs.

### 1990s · What to bind, what to unfold and when to stop

An *offline* specialiser commits many decisions in advance. A binding-time analysis labels arguments and subexpressions static or dynamic. A safe analysis can still be useless if one late fact contaminates an entire record. Split the record into components. For a reference keep the kind, coordinate recipe, resolved sheet, current extent and fetched contents distinct. For a function separate identity, argument interpretation, invocation policy and result. Binding time describes availability. Permission to execute also requires evidence about effects, control and failure.

An *online* specialiser inspects the actual values and residual forms as it goes. It can exploit a constant shape or a selected branch cheaply. Its costs include work during a user request, repeated variants and unpredictable compilation time. A hybrid is natural here. Decide statically what *may* be folded. At a hot site exploit particular facts only if the expected saving covers a guard, a miss and the space for the variant.

*Polyvariance* means producing more than one residual version of the same definition. Specialising an aggregation function for a scalar, a direct area and a computed array can remove different work. Specialising it for every cell address and numeric literal can reproduce the entire workbook as code. Memoising an identical specialisation request closes cycles. It cannot stop an infinite sequence of different keys. Generalisation deliberately forgets some static facts so later calls meet an earlier key.

There are two different directions of reasoning here.

| Direction | Research idea | Practical impact |
|---|---|---|
| From two concrete programs towards a shared pattern | [Anti-unification and generalisation](https://ijcai.org/proceedings/2023/736) finds a common term with substitutions that recover both inputs | Infer typed slots for differences. Require reconstruction of every example. Repeated variables impose equality constraints |
| From a program and known facts towards more specific code | [Positive supercompilation](https://www.cambridge.org/core/services/aop-cambridge-core/content/view/4EEE2EBC972AA2FDC861EF7A713EE898/S0956796800002008a.pdf/a-positive-supercompiler.pdf) develops Turchin's idea of driving computations, splitting on cases and folding recurring configurations | Propagate branch facts locally. Join without silently transferring a fact to a path on which it was never established |
| Detecting future growth | [Leuschel on homeomorphic embedding](https://stups.hhu-hosting.de/downloads/pdf/Le98_71.pdf) recognises a previous structure inside a growing one | Use growth as a reason to stop or generalise. It says nothing by itself about the semantic equivalence of two calls |

The first direction creates *more* holes. The second fills selected holes. Treating those as inverse design moves is useful. Only the reconstruction and execution laws make them safe. A general growth test over syntax also needs an abstraction of unbounded literals and names. A hard cap and a generic call are attractive first choices.

### Reification has several precise meanings

In [Berger and Schwichtenberg's 1991 normalisation work](https://www.math.lmu.de/~schwicht/papers/lics91/paper.pdf), a semantic value can be converted back to a syntactic normal form. In [Danvy's type-directed partial evaluation](https://www.brics.dk/RS/96/15/BRICS-RS-96-15.pdf), the type guides how to reflect residual expressions into the semantic world and reify semantic values back into code. At a function type a fresh symbolic argument is supplied to a semantic function, and its output is reified under a binder. At base types a residual expression may already represent the answer. This explains how an evaluator can double as a code producer.

That appealing description assumes suitable types and effects. Reifying a function must never mean invoking an arbitrary XLL with a dummy argument. Danvy's effect-aware treatment is particularly instructive. Emitting explicit local bindings preserves evaluation order and shares intermediate results. If a computation can sample the world, suspend, fail or consume an invocation identity, duplicating its expression changes the program. A let-binding must itself sit under the control that entitles the computation to run.

For DNA Calc, distinguish four objects that are too easily all called “reified”.

| Object made explicit | Example | Lifetime and constraint |
|---|---|---|
| Syntax of a remaining calculation | A typed instruction to request a range and reduce it | Shareable with the right bindings. This is residual code |
| Control that has yet to run | Resume the multiply on the supplied lane, then feed the reduction | Belongs to one invocation. A first-order representation of a continuation |
| Evidence of observations | Which prefix was consumed, how empty cells were established, which callable answered | Reusable only while its validation premises hold |
| Materialised data | A dense array of already fetched numbers | Optional storage with ownership, ordering and memory costs |

The last three are engineering applications of making implicit information explicit. Only the first is directly the semantic-to-syntax operation above. [Ager, Biernacki, Danvy and Midtgaard](https://www.brics.dk/RS/03/13/index.html) explain the different derivation of control states through continuation passing and defunctionalisation. That distinction points directly to the suspended-arithmetic defect in §05.

### When the static input arrives in instalments

[Tempo's incremental partial evaluation](https://imagine.enpc.fr/~renaud.marlet/LaBRI/papers/PLDI99-Marlet-et-al.pdf) treats data that arrives in stages. The expensive mistake in a spreadsheet is picking one universal “compile time”. A workbook can be opened before its add-ins are registered, copied before its targets are resolved and recalculated before all external data is available. An earlier stage can prepare work for a later one. Each stage should retain exactly the unresolved dependencies and a route to the more general program.

[MetaML](https://www.sciencedirect.com/science/article/pii/S0304397500000530) made stages explicit in the programming language. Later [lightweight modular staging](https://www.cs.purdue.edu/homes/rompf/papers/rompf-wf16.pdf) used the host language to distinguish ordinary values from representations of future computations and to build an optimisable intermediate representation. The practical example in [Rompf and Amin's SQL compiler](https://www.cs.purdue.edu/homes/rompf/papers/rompf-icfp15.pdf) is especially close. Fix the query and schema, leave records dynamic, and the machinery that interprets the query can disappear inside the loop. For DNA Calc, fix a column's argument protocol and addressing pattern while leaving observed cell values and the active lanes dynamic. An Excel reference can escape as a reference. A relational row value alone cannot represent it.

The more demanding performance question is whether interpretation overhead disappears to a specified standard. [Jones's account of optimality](https://www.nii.ac.jp/userimg/lectures/neiljones/TokyoSlidesOptimality-2.pdf) makes the comparison relative to a language and cost model. Here a good first target is zero repeated syntax decoding inside a homogeneous run, with no extra dynamic reference resolutions beyond those required by the chosen semantics. Comparing against native code that ignores Excel errors, observation or numeric policy is uninformative.

## 17 · Sestoft's spreadsheet laboratory

### Three different solutions to repetition

Start with the [2006 Corecalc report](https://researcher.itu.dk/en/publications/a-spreadsheet-core-implementation-in-c/), particularly [§2.8](https://www.itu.dk/people/sestoft/corecalc/ITU-TR-2006-91.pdf#page=34), the [draft book, §4.1](https://www.itu.dk/people/sestoft/corecalc/spreadsheet-20120115.pdf#page=71) and [Sestoft's project page for Corecalc, Funcalc and the 2014 book](https://raspi.itu.dk/people/sestoft/funcalc/). This is a remarkably coherent experimental programme. It starts with editing, reference identity and recalculation, proceeds to programming in the grid, and finally makes the grid itself a source language for a compiler.

**Copying.** A coordinate component can store an absolute index or a signed displacement. In D7, `B7+$A$1+D$3+$C7` means “two columns left on this row, the fixed A1, this column on row 3, and column C on this row”. The same representation works in E8. The new instance supplies the origin. Moving a formula while retaining its targets can require changing the displacements. Inserting a row can change an absolute target. Sharing syntax does not excuse the edit machinery from transforming references.

**Support.** The forward question is “what might this formula need?” The reverse question is “who might be affected by this edit?” For 5,000 copies summing the same 10,000 cells, the draft contrasts 50 million individual relationships with 10,000 compact descriptions of readers. This is a change of representation of a relation. It preserves a way to answer the reverse question. It does not perform any additions.

**Calling a subgrid.** [Peyton Jones, Burnett and Blackwell (2003)](https://www.microsoft.com/en-us/research/publication/a-user-centred-approach-to-functions-in-excel/) had argued for designing function definition around spreadsheet users. In Funcalc a function has designated inputs and an output. The reachable intermediate cells give its body. A cell can become a local variable, a dependency a data-flow edge and a conditional reference a control-flow problem. This is the key intellectual move. The programmer can still edit cells and inspect example calculations. A call need not mutate that example sheet to evaluate the function. That idea transfers both to Excel LAMBDA and to regions of ordinary workbooks that happen to have stable interfaces.

### Compiling a sheet-defined function

Read [Sestoft and Zeilund, *Sheet-defined functions*, especially §5](https://studwww.itu.dk/~sestoft/papers/sestoft-iseud2013.pdf) alongside [Sestoft, *A Spreadsheet Core Implementation* project materials](https://raspi.itu.dk/people/sestoft/funcalc/) and [*Online partial evaluation of sheet-defined functions*, §§4–8](https://arxiv.org/pdf/1309.5137). The following reconstruction emphasises why the order matters.

1. Work backwards from the result. Stop at formal inputs and boundaries of the function. Cells outside the slice need no code. The intrafunction dependency order has to exist. Recursive function invocation is a different mechanism from an internal cycle.
2. Establish a topological order so a cell's local can be bound before its uses. Turn cell formulas into expressions over arguments, locals, constants and remaining operations. Inline suitable single-use expressions. Retain a binding when there are multiple uses.
3. Recover conditions under which each shared intermediate is actually needed. A topological order of possible dependencies alone can evaluate too much. Traverse uses backwards. Conjoin branch requirements along a path and disjoin the demands from different uses.
4. Arrange for the controlling tests to be available. If the test itself is expensive or volatile, compute it once at the right occurrence and use its saved outcome. Guard dependencies can change the order, so order again.
5. Generate code for the resulting expressions and locals. Funcalc targets the .NET execution environment. The valuable interface for DNA Calc is the structured representation immediately before target emission.

Their `REPT4(s,n)` example is a better compiler test than a column of additions. A recursive intermediate, B68, must be skipped at the base case. Computing every reachable cell unconditionally can diverge there. Substituting the intermediate twice into its user duplicates the recursion. The paper analyses a change from work proportional to output size to quadratic dependence on n for fixed s. A compiler must discover both **where** to bind and **whether** to demand the binding.

Here is a related example constructed for DNA Calc. Let `t` denote one shared computation in a subgrid. Its two consumers are `IF(p,t,0)` and `IF(q,1,t)`. In a pure, total, Boolean, strict outer sum the need for t is `p ∨ ¬q`. It is tempting to emit that guard first. Now let q be a host call, or let the first operand sometimes stop evaluation. Deciding the disjunction eagerly can cause a new call or observe an error too early. For a vector result, one lane can request t while the next suppresses it. A safe implementation is a demand-driven local with a per-occurrence state, or a guard proven to use only already entitled tests. Boolean simplification alone is inadequate.

### From closures with holes to residual spreadsheets

Funcalc offers a revealing separation. A closure packages a function and some arguments, with `#NA` in positions still to be supplied. Application fills the missing positions. Specialisation constructs a function adapted to the supplied arguments and can reuse that specialised version. The representation used by the prototype is a warning for an Excel implementation. `#N/A`, blank, an omitted argument, an empty string and an unfilled internal parameter are five distinct states.

In [§§6–7 of the specialisation paper](https://arxiv.org/pdf/1309.5137#page=12) the compiler already has a list of cell computations and an expression representation. Partial evaluation walks this list with an environment. A known input maps to a constant, a remaining input to a residual argument. A cell that becomes known can disappear into the environment. A dynamic intermediate becomes a fresh residual local and the environment records how to refer to it. Subsequent uses share the local. Feed the residual list back through compilation, including the work to recover useful evaluation conditions. A new specialised function can itself be specialised further.

That architecture avoids a common failure. A constant folder operating on independent cell formulas never sees the value propagated through the local for a preceding cell. A tree rewriter inlining the whole grid loses sharing. A compact ordered list plus a mapping from old identities to new expressions has both properties.

There are deliberate limits. Reads of the surrounding ordinary workbook stay live. Volatility and external calls require special treatment. Having all apparent arguments in hand is insufficient reason to execute a function at compile time. See the paper's treatment of residual calls and its separation between editing ordinary sheets and calling relatively stable functions. DNA Calc can refine that economic split. A region of an ordinary sheet with a million identical copies may be a better compilation target than an infrequently used named function.

### The example to reproduce before specialising recursion

In [§7.2 and example 8.4](https://arxiv.org/pdf/1309.5137#page=15), `EXPSAMPLE(p,n)` compares a fresh random draw with p, returning n on success and recurring at n+1 otherwise. Suppose p is 0.15 and n is 1. Both inputs are known. The outcome of the comparison is still unknown.

- Unfolding calls under the unknown test can create an endless tree of residual conditionals.
- Keeping calls while generating a specialised function for each pair `(0.15,1)`, `(0.15,2)`, … can generate an endless family.
- Generalising the changing argument n under dynamic control preserves a useful fixed p and leaves a finite residual recursive call. The sample remains a runtime event.
- This heuristic has a boundary. The paper's decreasing factorial applied to −1 can keep generating new static requests even without a dynamic test. A production engine needs an independent upper bound on specialisation effort.

The two failures are different. Limit expression growth *and* distinct requests. Allocate an identity for a residual definition before processing its body so exact re-entry can refer to it. If the next key keeps changing, generalise or emit the ordinary call. The ordinary evaluator remains responsible for Excel's recursion limit and observable error. Compiler exhaustion must not masquerade as a spreadsheet error.

### What subsequent spreadsheet work adds

| Work | What to take | Boundary for this review |
|---|---|---|
| [Bock and Biermann, Puncalc](https://doi.org/10.1007/s11227-019-02823-8), Fig. 6, and [Bock on dynamic cycles](https://doi.org/10.1002/cpe.6218), §§7–8 | A late `INDIRECT` edge can point into another worker's active calculation. Ownership, waiting and detecting a cycle answer different questions | Re-evaluating speculatively requires a replayable computation. An add-in call can be externally visible before a cell publishes |
| [Bock, Bøgholm, Sestoft and colleagues, operational semantics, 2020](https://researcher.itu.dk/ws/files/85284728/1_s2.0_S2590118420300204_main.pdf) | Specify the evaluation relation for a smaller spreadsheet language including sheet-defined functions. Separate the relation from its implementation | Its deliberately restricted value language leaves out important Excel distinctions including strings and dates |
| [The 2022 cost semantics](https://researcher.itu.dk/ws/portalfiles/portal/92261161/1_s2.0_S2590118422000120_main.pdf), §§3–5 and 8 | Attach work to derivations, distinguish full and minimal recalculation, approximate traces under unknown inputs, and reason about parallel span | Bounds in the abstract model concern the covered finite derivations. They do not establish termination, wall time or which dirty-work policy Excel implements |
| [Tang and colleagues, TACO](https://arxiv.org/pdf/2302.05482) | Exploit fixed and relative endpoints, including mixed patterns, to compress and query formula graphs | A sliding range, a growing prefix and an identical range can all be described compactly. Their numerical reuse laws differ |
| [DataSpread's Anti-Freeze](https://people.eecs.berkeley.edu/~adityagp/papers/dataspread-async.pdf) | Visible results and interaction latency matter independently of total calculation throughput | A useful scheduling priority does not grant permission to present a stale result as current |
| [Hadar and Itzhaky, Onward! 2023](https://2023.splashcon.org/details/splash-2023-Onward-papers/1/Scalable-Spreadsheet-driven-End-User-Applications-with-Incremental-Computation) | Compile spreadsheet-driven applications and adapt finite differencing to maintain table computations | A table model with incrementally maintained aggregates needs extra justification for the ordered, typed and error-sensitive reductions of Excel |

The last point matters for originality. Compiling spreadsheet fragments, deriving demand, specialising functions, compressing references and incrementalising table computations all have precedents. The research opportunity is to make them work together while preserving Excel's peculiar observations under edits, suspension, multiple numeric targets and host interaction.

## 18 · How modern compilers exploit an interpreter

A spreadsheet processor has an unusual advantage over a general-purpose optimising compiler. Its users keep handing it small programs with explicit dependencies, repeated structure, long-lived schemas and observable edits. Much of the information a speculative compiler must laboriously infer is already available. The question is which engine state to expose and which speculation to buy.

### Four ways to remove dispatch

| Approach | Where the fixed program comes from | What survives a surprise | What I would borrow |
|---|---|---|---|
| [Bolz and colleagues, PyPy meta-tracing, 2009](https://stups.hhu-hosting.de/downloads/pdf/BoCuFiRi09_246.pdf) | Trace a hot execution through an interpreter. Mark guest code and position so traces distinguish meaningful guest loops | Guards lead out of the recorded path. Other paths can acquire their own traces | Profile recurring *guest* operations including source site. An undifferentiated hot Rust dispatch loop is a poor compilation unit |
| [Würthinger and colleagues, Truffle and Graal, PLDI 2017](https://chrisseaton.com/truffleruby/pldi17-truffle/pldi17-truffle.pdf) | Specialise a structured interpreter with respect to its program and stable facts. Keep selected boundaries opaque | Invalid assumptions require a reconstructible frame and deoptimisation. Repeated failures need a retreat policy | Keep the current interpreter's resume state a first-class target. Put boundaries around providers and rare operations |
| [Fallin and Bernstein, weval, PLDI 2025](https://www.c1f.net/pubs/pldi2025_weval.pdf) | Specialise ahead of time over a compiled interpreter using explicit contexts, for instance the guest PC. Different contexts split a host block, compatible flows meet within one context | Unknown facts join into dynamic values. State represented symbolically must be made concrete where required | Use a worklist over plan position, argument mode and a small set of shape facts. Split only where it eliminates decisions |
| [Huemer and colleagues, partial-evaluation templates, CGO 2026](https://2026.cgo.org/details/cgo-2026-papers/21/Partial-Evaluation-Templates-Accelerating-Partial-Evaluation-with-Pre-compiled-Templ) | A hand-written generator prepares parameterised compiler graphs for common interpreter operations ahead of individual compilation | Uncovered code still needs the general mechanism | Cache how to lower a direct read, a scalar binary operation or a guarded call protocol once per implementation version |

The last two are especially interesting for portable Rust. A formula template groups guest programs. A prebuilt snippet for lowering an opcode groups *compiler work*. One workbook might have almost no repeated formulas but millions of identical address and arithmetic operations. The snippet approach could still win. Conversely a single repeated formula can get most of the gain from a shared interpreted plan without a code generator.

Imagine two incoming edges to an addition. On one, both arguments are known numbers. On the other, one can be a cell error. A tracer may guard the common case. A structural specialiser might emit both paths. A context-sensitive worklist can merge the paths and emit the ordinary typed operation at this join. All three are legitimate decisions. The best one depends on side-exit cost, path frequencies and the price of reconstructing the missing argument state. Excel error frequency can change drastically during a paste. Measure both stable and unstable histories.

### Reifying effects and optimisation boundaries

[The JAX design note on sequencing effects](https://docs.jax.dev/en/latest/jep/10657-sequencing-effects.html) describes a problem that appears when an apparently data-parallel graph contains operations whose *order* is observable. Artificial data dependencies, often called tokens, can express an order the pure data graph would otherwise omit. A spreadsheet call can have several such dimensions. It might require the main thread, own an asynchronous result, use caller identity and synchronously request another reference. A token for a single ordering constraint can be useful. Treating it as an all-purpose licence to record or replay the call is unsafe.

A second temptation is equality saturation. [The egg work](https://arxiv.org/pdf/2004.03082) shows how to keep many equivalent expressions and extract a cheap one under a cost model, with analyses attached to equivalence classes. In this project use it, if ever, first for exact address arithmetic on a proved in-bounds domain or for pure Boolean guard algebra after tests have been obtained. Equality saturation inherits every unsound equation admitted to its rule set. It cannot repair an inappropriate commutativity rule for error selection, a conversion from reference to value, or an invalid floating-point identity.

Two recent directions sharpen the design. [Work on modular let insertion, ICFP 2026](https://icfp26.sigplan.org/details/icfp-2026-icfp-papers/4/Let-It-Be-Optimized-Building-Multi-Stage-Evaluators-with-Let-Insertion-and-Optimizat), addresses how to compose staging and optimisations while introducing explicit bindings. A spreadsheet analogue is to expose “bind this one evaluated occurrence under this guard” as a common operation. [The PEPM 2026 study of retargeting an abstract interpreter](https://ropas.snu.ac.kr/~jwahn/pepm26-paper.pdf) suggests a second use for the same source semantics. Specialise an *analysis* as well as an executor. In DNA Calc an analyser could emit a formula-specific program for discovering possible dependencies and blockers. Such a program must over-approximate demand or explicitly report an unknown case.

Finally, [Adettu, Banik and Zhao's 2026 review](https://www.sciencedirect.com/science/article/pii/S2590118426000432) organises a corpus of 44 systems around clear staging, disciplined effects, a representation suited to specialisation and control of growth. Those four concerns explain why I would expose a small, typed residual language before entertaining a native backend. The attractive feature of this domain is that the project already models many of these facts. The difficult one is that several observable Excel distinctions are invisible in ordinary compiler IR.

## 19 · From an optimised call to an optimised history

### The missing historical bridge

The most directly useful early follow-up for CalcEngine is [R. S. Sundaresh, *Building Incremental Programs using Partial Evaluation*, Yale TR 828, 1990](https://cs.yale.edu/publications/techreports/tr828.pdf). The idea is stronger than applying a specialiser to an expression once. Decompose the input into projections. Prepare residual computations for useful ways the input can change. When a change arrives, re-establish the affected portions and use the remaining preparations to supply the answer. Then use partial evaluation again to remove machinery from the implementation of that incremental strategy.

Translate this to a workbook. Let `V(structure, market, trade, shock)` be a valuation. For rapid successive shock changes, specialise with respect to the complement of shock. When a trade changes, the old preparation may be wrong even if the next *answer* happens to agree. A different preparation may be profitable for repeated trade edits. Enumerating all subsets is exponential. Workload classes such as input substitution, append, fill-down, market refresh and tab reorder are a practical basis. Record the actual assumptions of each prepared computation. Materialise only the variants used often enough.

There are now two separate obligations. Write `W` for current workbook and environment, `δ` for an admitted change, `K` for retained state, and `≈` for the agreed observable relation.

```text
specialisation
  assumptions(W) ⇒ run(residual, holes(W)) ≈ evaluate(program, W)

maintenance
  Valid(K,W) ∧ W′ = apply(W,δ) ∧ update(K,δ) = (answer,K′)
    ⇒ answer ≈ evaluate(program,W′) ∧ Valid(K′,W′)
```

The last conjunct is the most important one for bug discovery. Take `IF(flag,A1,B1)` with both data cells 7. Flip the flag. A cache can return 7 correctly while retaining the wrong selected input. Change only B1 next. Static scheduling in a particular engine may still rescue the result. Use an indirect target or inspect the dynamic read evidence directly to force the distinction. One-step value tests cannot establish maintenance.

### What the later incremental-computation families contribute

**Finite differencing and change programs.** [Liu and Teitelbaum, 1995](https://www3.cs.stonybrook.edu/~liu/papers/Inc-SCP95.pdf) study deriving a computation for a changed input using an available old result, with an explicit concern for whether reuse is cheaper than recomputation. [Cai and colleagues, PLDI 2014](https://www.informatik.uni-marburg.de/~pgiarrusso/papers/pldi14-ilc-author-final.pdf) give a calculus of changes and derive change functions compositionally, including for higher-order programs. A change to a spreadsheet can be represented by replacement, insertion, a moved rectangle, a new binding or a changed set of occupied spill cells. It need not be a numeric difference.

**Retained intermediates.** [Giarrusso, Régis-Gianas and Schuster, 2019](https://pl.cs.uni-tuebingen.de/publications/giarusso19incremental.pdf) show why a derivative alone can waste work. Transform the base computation to return intermediates and transform the update to consume and renew them. In a spreadsheet these could be typed input classifications, a search structure, a chosen branch with its read evidence, or a prefix accumulator. The cache has an invariant that relates it to the original input. Keeping every intermediate blindly increases memory traffic and pins dead documents. Plan selection needs a retained-byte budget.

**Change propagation and names.** [Adapton](https://matthewhammer.org/adapton/adapton-pldi2014.pdf) uses demand in incremental computation. [Incremental computation with names](https://arxiv.org/pdf/1503.07792) gives reusable identity to subcomputations across change. A recalculator can preserve a logical occurrence across a move when its edit semantics say so. Identical text and an identical current address are each inadequate. A newly pasted formula at an old address can belong to a different invocation history. A persistent identity helps find an old computation. Current evidence determines whether it can still be used.

**Scheduler versus rebuilder.** [Mokhov, Mitchell and Peyton Jones, *Build Systems à la Carte*](https://ndmitchell.com/downloads/paper-build_systems_a_la_carte_theory_and_practice-21_apr_2020.pdf), usefully separates the logic deciding order from that deciding whether a result needs rebuilding. The distinction survives dynamic discovery. In DNA Calc there is a further decision about which outputs may become visible together. Preserve the current command, publication and stale-result contracts even if another system can defer most work until a consumer asks.

**Algebraic deltas.** [DBSP](https://mihaibudiu.github.io/work/budiu-sigmod24.pdf) shows the power of incrementalising computations over streams with suitable group operations. It suggests exact update laws for multiplicities in reverse indexes and maintenance of membership. Removing one dynamic origin of an edge must leave a static origin in force. For Excel binary64 reductions, the group laws generally fail. The same edit event can legitimately use a delta to maintain an index and an ordered replay to maintain its value.

**Specialising changing infrastructure.** [Ruffy and colleagues, HotNets 2024](https://cs.nyu.edu/~apanda/assets/papers/hotnets24.pdf) study changes in networking control-plane information. Configuration can be stable enough to specialise and still change more frequently than the program itself. Think of the workbook as supplying a configuration to calculation, with name definitions, target policies and catalogue registrations changing on separate clocks. Maintain the assumptions on which generated code relies independently of the data dependencies which make individual cells dirty.

**More recent evidence.** [Differential execution, ECOOP 2025](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.ECOOP.2025.20), and [Erdweg, Xu and Bitar's 2026 lexical tracing paper](https://publikationen.bibliothek.kit.edu/1000192219/179208164) develop a way of aligning old and new executions. The latter's mechanisation in Rocq makes cache stability and the correctness and completeness of the studied semantics explicit. A source site, enclosing invocation and dynamic occurrence are useful alignment information for a MAP child or named lambda. They do not prove that the child's environment still agrees. [Zaiser and colleagues, 2026](https://arxiv.org/pdf/2606.05348) use incremental computation for repeated related probabilistic executions. The transferable idea is to separate deterministic work available for reuse from the protocol responsible for obtaining new samples. A spreadsheet's RAND or external feed has its own protocol.

### Which technique should own which problem?

| Symptom | First mechanism | Failure if applied too broadly |
|---|---|---|
| Thousands of copies differ only by origin or literals | Generalise and specialise a typed formula family | Silent conflation of names, tables, argument provenance or literal spelling |
| One UDF wrapper repeats a stable protocol | Specialise dispatch and conversion recipes | Caller context or invocation count disappears |
| Thousands of edges have the same address rule | Compress the relation, derive reader queries | Expanded cycle behaviour or a self edge changes |
| Many owners actually demand the same pure work | Materialise one result with shared evidence at a consistent input state | A later owner receives stale inputs or an error from the wrong traversal |
| A small edit repeatedly changes the same subset | Derive an update program and maintain its validity invariant | The first answer agrees, the next edit fails |
| Every program is unique but opcode sequences recur | Prebuild target-independent lowering templates | More compilation time than interpretation saved |

The deepest connection is that an incremental evaluator is itself an interpreter. Specialising it to a recurring *edit pattern* can produce a compact repair program. A specialiser is also a computation with dependencies. Incrementally maintaining its results can reduce recompilation. Keep separate budgets for these two directions or the optimiser can spend the entire calculation maintaining itself.

## 20 · CalcFml as a staged formula compiler

**Implementation proposal.** The rest of this extension distinguishes today's code, measurements on that code, designs to test, and conjectures. The review in §§01–14 has its own source pin. Here the links are to a8d4dd30. The vocabulary below describes proposed contracts. It does not assume a rewrite or require new public Rust types.

### Where the stages already exist

| Read in this order | Current role | First change I would experiment with |
|---|---|---|
| [DNA_CALC_REIMPLEMENTATION_PLAN.md 314](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/docs/plan/DNA_CALC_REIMPLEMENTATION_PLAN.md#L314) and [lib.rs 8](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-syntax/src/lib.rs#L8) | The plan separates spelling, canonical template, binding, caller and frame. Literal identity belongs to the exact template. Cell, name and rule placement have different semantics | Retain this contract. Add a second, coarser index for candidate families and count reconstructions separately |
| [E · recalc.rs 3521](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L3521) and [E · recalc.rs 3541](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L3541) | Select block source and source anchor or inline text. Decode UTF-16, build a placement key, use sheet and formula form. Check name and callable proofs on cached plans. Unbound qualifiers receive special handling | Instrument the cost and failure reason of each gate. Use full lexical classification before generalising anything |
| [E · recalc.rs 3566](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L3566) and [E · recalc.rs 3594](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L3594) | A traced path can recompile. A bounded short-lived spelling map admits position-independent sources during a batch, with a 4,096-entry guard | Keep a trace-site map per source. Measure hits separately from the durable template cache |
| [F · eval/compile.rs 477](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/compile.rs#L477) and [F · eval/compile.rs 514](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/compile.rs#L514) | Entry checks, sites and root lowering give much better evidence than raw text for which distinctions matter | Derive a conservative description of the original formula here, before eliminating any code |
| [F · eval/mod.rs 91](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/mod.rs#L91), [F · eval/mod.rs 952](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/mod.rs#L952) and [F · eval/mod.rs 1138](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/mod.rs#L1138) | An exact compiled plan includes typed instructions. A number is stored by bits. Sharing hashes the compiled object and checks equality against live weak entries | Retain structural equality on collisions. Count this as allocation reuse when compilation has already happened |
| [F · eval/mod.rs 1166](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/mod.rs#L1166) and [F · eval/mod.rs 1229](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/mod.rs#L1229) | Instantiation supplies an anchor and placement-dependent information | Place a shared residual body with immutable parameters per exact instance. Allocate mutable execution state per invocation |
| [F · eval/mod.rs 197](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/mod.rs#L197), [F · eval/mod.rs 218](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/mod.rs#L218) and [E · state.rs 1756](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/state.rs#L1756) | Name memo candidates and blockers already express distinctions between local environment, recursion, volatility, external inputs, unknown calls and reads needing certification | Treat eligibility as analysis. A candidate is not a cached value. Use it to find useful experiments and explain missed reuse |
| [F · eval/run.rs 327](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/run.rs#L327), [F · eval/run.rs 750](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/run.rs#L750) and [F · eval/run.rs 4592](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/run.rs#L4592) | Input readiness, final answer selection and the policy for arguments passed unread are observable parts of execution | Keep these on the ordinary path until the residual operations implement the same protocols |

A project-specific trap is counting an interned plan as an avoided compilation. Record at least lexical scans, parses, semantic binds, lowerings, candidate lookups, exact comparisons, emitted variants and distinct live body handles. A million lexical scans on a million imported strings can be unavoidable. A million semantic compilations followed by one live handle still waste most of the opportunity.

### The first discriminator is an Excel observation

In the acceptance fixture at [l1.rs 1017](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/tests/acceptance/l1.rs#L1017) let U stand for the inline expression below. It is a typographical abbreviation here. Creating a defined name or wrapping it in LET would introduce another semantic variable.

```text
TRANSPOSE(INDEX(GROUPBY({"p";"q"},{1;2},LAMBDA(x,{3,1,4}),0,0),1,2))
```

| Form with U expanded at the site | Expected in the repository fixture | Optimisation it constrains |
|---|---|---|
| `IF(FALSE,CELL("row",A1),COUNT(U))` | 3 | Erasing a dead branch before collecting the formula's answer policy |
| `XLOOKUP(COUNT(U),A1:A3,B1:B3)` | 10 | Treating every equal set of cells as the same kind of argument |
| Substitute `IF(TRUE,A1:A3)` or `LET(r,A1:A3,r)` for the first range | 30 in both cases | Forwarding a reference across a wrapper and forgetting how the reference was produced |
| `N(OFFSET(A1:A1,COUNT(U),0))` versus `ABS(OFFSET(A1:A1,COUNT(U),0))` | 2 versus 4 | Assigning a single context-free scalar to the intermediate before consulting the consuming operation |

See [l1.rs 805](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/tests/acceptance/l1.rs#L805), [l1.rs 885](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/tests/acceptance/l1.rs#L885), [l1.rs 974](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/tests/acceptance/l1.rs#L974) and [l1.rs 1030](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/tests/acceptance/l1.rs#L1030). Use the fixture's own data when reproducing it. Its comments refer to Excel 16.0.20625 examples, sometimes with a different arrangement of the two columns. These are project observations. I did not independently run Excel for this extension.

**Independent engine control at a8d4dd30.** Six fresh models, each with a dynamic formula at D1, A1:A3 = 1, 2, 3 and B1:B3 = 10, 20, 30, gave the following Fast-mode observations. `COUNT(U)` and `IF(FALSE,1,COUNT(U))` both gave core 1 with a retained whole value 3. Replacing the dead 1 by `CELL("row",A1)` gave core 3. The three XLOOKUP cases gave 10, 30, 30. Every target validated. This is a different observation from simply reading a displayed number.

There is a second trap for anyone trying to reproduce it. I supplied the loaded channel with `_xlfn.GROUPBY`, `_xlfn.LAMBDA`, `_xlfn.XLOOKUP`, `_xlfn.LET` and the corresponding `_xlpm.x` and `_xlpm.r` parameter spellings, without a leading equals sign. In an initial multi-cell probe using bare entry spellings, the standalone group expression produced a name error and COUNT produced 0. Keep entry and loaded channels explicit in a family key or normalise them through a checked common representation.

The implementation at [F · eval/mod.rs 560](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/mod.rs#L560) inspects instructions, including function values, for spellings affecting `shows_answer_over_whole`. At [F · eval/run.rs 750](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/run.rs#L750) that property can switch the returned value to its whole-array counterpart. Erasing the call and then recomputing the property from the smaller instruction list changes the language. Conversely, preserving the property by executing the unwanted branch also changes the language.

**Record the original policy once.** Retain the original syntax and exact semantic plan as authority. Project from them the facts a residual body needs. Carry the policy separately through specialisation. Preserve provenance at each use where a consumer can distinguish a written reference, a computed one-cell area, a selector written literally, or a result obtained through another expression. A top-level flag solves this one CELL case. It cannot solve argument provenance generally.

### How to implement formulas with holes

Start with an explicit prepared-formula API internally and an opportunistic matching path for imported formulas. Both should feed the same ordinary binder. The former already knows where a caller intends parameters. The latter must *discover* useful parameters without changing what was written.

| Typed hole or parameter | What varies | Required information | Initial policy |
|---|---|---|---|
| Origin | Cell, sheet or invocation location | Placement class, relative and absolute axes, edge behaviour, scope | Keep the existing placement mechanism |
| Written numeric literal | Exact bits of a numeric token | Token slot, written-number construction, sign as parsed, source span and spelling for rendering | First new family. Admit only selected scalar arithmetic operand positions |
| Text or logical literal | Excel text units or Boolean | Provenance, missing versus present, locale and any binding rule controlled by the text | Later. Exclude metadata-sensitive string positions, such as a dynamic address |
| Array constant element | Payload in a known shape | Shape, row-major position, element construction and cardinality | Separate class. [F · eval/mod.rs 970](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/mod.rs#L970) makes a written number differently from an array element |
| Bound object | Name, table, column, sheet span, callable | Resolved identity, lookup scope, proof of selection or proof of absence, version and applicable form | A guarded environment parameter. Never just the displayed name |
| Runtime value, reference or thunk | Data read during evaluation, an unread argument, lambda environment | Identity, expected protocol, demand condition and effect restrictions | Always dynamic in the first implementation. A hole is never an Excel error or a blank |

**Example.** C7 contains `B7*1.15+$F$1` and C8 contains `B8*1.20+$F$1`. Under identical binding premises the body can be represented as follows. The lines denote typed data flow. Execution must still use the ordinary operation-specific demand order and suspension protocol.

```text
r0 = local reference (column −1, same row)
r1 = local reference (absolute F, absolute 1)
x  = read r0 at this origin in this operand context
y  = multiply under target policy (x, writtenNumber(parameter 0))
z  = read r1 at this origin in this operand context
out = add under target policy (y,z)
```

C7 and C8 have different exact identities, different parameter vectors and different source spans. The recipe for F1 is shared even if its current value is unknown. Binding F1 to a constant would require evidence about a read, including when the read was demanded. Keep it residual. A unit of execution can therefore be shared before a workbook is available. The data and permission to use it arrive later.

Now compare `B7*2+2` with `B8*3+3`. A least general pattern could reuse the same slot twice. A future `B9*3+4` must fail the repeated-slot equality check. Starting with independent positional slots sacrifices one possible equality and avoids this failure. Never infer an equality guard from how frequently it held. If two examples differ in both operator and literal, keep separate bodies until a measured reason exists to parameterise the operator protocol.

### A matcher with a proof obligation

1. **Enter through the real grammar.** Keep source channel, notation, separators, leading implicit intersection, formula form and placement class. Retain the original UTF-16 source, trivia and offset mapping. In loaded formulas preserve the interpretation of future-function prefixes, qualified names and unresolved sheets. Recognise reference tokens with the same parser the binder uses. Do not convert arbitrary letters in front of a colon to column offsets.
2. **Collect candidates cheaply.** On an exact miss use the existing token stream, emitting a fingerprint of unambiguous structure and only the approved slot kinds. Treat decimals, exponents, signs, strings, escaped quotes, structured references and names as syntax, never a regular expression over digits. If classification is uncertain, decline. An explicit prepared API can provide a typed slot map directly.
3. **Learn on the slow path.** Initially compile candidate examples normally. Walk their typed instruction and operand graphs in lockstep. Preserve binder structure, local identities modulo justified renaming, callee, argument role, control blocks, origin class, observation sites and all source-sensitive flags. At a legal differing leaf introduce a parameter. At any other difference split or decline. A caller cannot inject formula text through a numeric parameter.
4. **Prove a left inverse for each admitted family.** Filling the slots and placement in the family must reconstruct the ordinary compiler's exact semantic object for this source, modulo explicitly documented allocation and diagnostic-site renaming. Check both directions of the site map, binding proofs and rejection behaviour. The original source remains the rendering authority. Equality of a hash or sampled results cannot stand in for this property.
5. **Move the hit earlier only after this works.** Store the verified pattern, the syntax checks required for matching, a parameter decoder, a binding recipe and a body. On a new source match, recheck those premises, build the exact descriptor and bind the slots. The fast path should avoid constructing a second full plan. Recompile a sample in shadow mode and compare reconstructions. Quarantine a mismatching family and fall back at the first failed precondition.
6. **Choose a representation using measurements.** Begin with immutable shared instruction storage plus a short vector of per-instance values and a mapping to authored sites. A generic load-parameter instruction is enough. If it adds a branch to every operator, use two operand encodings or prepare a small operand table at entry. Measure indirection, allocation, memory locality and time to first result on unique formulas too.

A useful intermediate design retains the current exact template ID and attaches an optional body handle plus decoder to its descriptor. A second level maps a *family pattern* to that body. A third, bounded table maps a body and selected proven facts to a faster variant. None is indexed by “whole workbook changed”. Each observation that was removed must have a corresponding guard, invalidation route or proof that it is independent of all future inputs.

### Concrete selection rules

| Stable fact | Work that can disappear | How a stale assumption is detected |
|---|---|---|
| Numeric operator, fixed operand positions | Syntax dispatch and operand layout | Grammar or lowering version, operand-role and form check |
| Local name resolved to a definition | Repeated search through scopes | Revalidate the selected definition **and** absence of nearer shadowing. A newly introduced local can break an old workbook-level binding |
| Structured reference resolved to a table column | Repeated parsing and column lookup | Table and column identities, table extent, owner membership and row role, sheet context and relevant schema edits |
| `SUM(A:C!$A$1)` | Parsing the two sheet endpoints and grid recipe | Preserve both sheet endpoints, ordering policy and workbook context. Re-resolve membership on tab edits |
| Callable resolved to a particular registration | Name lookup and argument convention selection | Registration identity and epoch, callable proof, caller permissions, dispatch chain and capabilities |
| A literal operation already evaluated under a numeric policy | A specific arithmetic or conversion instruction | Operation-specific proof plus target, mode and every policy actually used, including locale or date system where applicable |
| Runtime read found to be numeric many times | Potential future tag checks in a hot loop | A hit-rate estimate is only a prediction. Guard actual tags and shape before the first operation whose meaning would change |

B1 and B2 in §06 supply mandatory adversarial pairs. For B1 the pattern matcher must preserve the first sheet name even where a text shortcut would encode two different letters as the same displacement. For B2, a reference text common to Sales and Returns can share the *recipe for resolving* a column. Sharing a bound reference requires the same table proof. Verify readers as well as the numbers 7 and 19. Add insertion of a new nearer name, a tab reorder, a table resize and a callable replacement between two uses of the same prepared formula.

### The residual language should be small

Keep one instruction semantics in CalcFml. An internal residual builder can consume the existing blocks. For each result carry a known constant or residual operand, a description of applicable source facts, and a conservative effect and demand summary. Constants, references, grids, closures, missing arguments, errors and pending work remain distinct. Use explicit locals and block arguments for joins. A residual value can point at an existing operand. Producing it need not allocate a syntax tree.

| Instruction family | Static action | Residual action |
|---|---|---|
| Literals and parameters | Decode and tag exactly once | Load a typed parameter or immutable literal |
| Arithmetic and comparison | Fold only admitted total cases using the very same target primitive and provenance rules | Call the normal primitive with original operand order and error protocol |
| Address, range, implicit intersection and spill reference | Compute a recipe or an in-bounds offset when its premises are known | Resolve against the correct origin, ask for a reference, a fact or a value as demanded |
| Conditional or lazy argument | Select an arm only for a proven, effect-free, correctly coerced controlling value. Preserve lexical facts | Branch on a runtime test or active lane mask. Keep skipped arms free of runtime reads |
| Local, name or lambda | Bind a proven immutable local once, retain lexical scope and closure environment layout | Force at the original demand site and preserve per-invocation sharing. Residualise recursive calls under budget |
| External operation | Preselect a protocol when registration is stable | Issue the actual call with a fresh or resumed invocation identity and policy |
| Suspend, return, publish | Identify a resume site and live slots | Carry actual state. CalcEngine alone decides placement, acceptance and publication |

As a practical first restriction, **generate no new arithmetic**. Permit only parameter substitution, prepared dispatch, known control selection under the stated conditions, and explicit sharing of existing pure, deterministic work. Once this is profitable, consider fusion of adjacent instructions without changing primitive boundaries. Later, common opcode snippets may be generated from the same definitions. A portable interpreter of these compact blocks gives a viable baseline for Rust, native hosts and Wasm.

## 21 · Two workloads and a regional compiler

### What I ran

I built the unmodified a8d4dd30 archive outside the working checkout with Rust 1.94.1, release, locked dependencies, Windows x64 on a Ryzen 7 4800H. Small external drivers used public APIs. Fresh one-sheet models, `NumericMode::Fast`, `Unobserved`, one serial `step` with unlimited budget, and `finish`. Formula input for the timing experiments used `FormulaText::new` in the loaded channel. Each measurement excludes model construction, engine construction and inspection of the results. After one 32-row warm-up per shape, five fresh pairs alternated which case ran first. All times below are medians in milliseconds. Total is the median of the individual totals. Phase medians need not add to it.

**These are engineering probes on a shared machine.** They do not establish Excel parity, peak throughput or the attainable benefit of a compiler. Ratios involve different authored programs. The important evidence is the shape of the costs, where they occur and what was already shared.

### A · The literal problem is mostly visible at the start

For rows i from 1 to N set `A[i]=i`. Compare B formulas `A[i]*2` with `A[i]*i`, inserting i as a decimal literal in the latter. Thus the last varying formula at 4,096 is `A4096*4096`. Count distinct live plan addresses via `Arc::as_ptr` on the instances, with the engine retaining all the plans.

| N | Literal | Live B plans | Begin | Step | Finish | Total |
|---:|---|---:|---:|---:|---:|---:|
| 1,024 | Fixed | 1 | 2.376 | 4.702 | 0.785 | 7.912 |
| 1,024 | Varies | 1,024 | 12.009 | 4.645 | 1.381 | 18.013 |
| 4,096 | Fixed | 1 | 12.870 | 25.388 | 5.220 | 51.070 |
| 4,096 | Varies | 4,096 | 74.376 | 26.725 | 9.445 | 107.682 |

These programs deliberately compute different values. The text lengths, decoding, allocations, key distribution and compilation all differ. The control isolates a promising *stage*, without attributing every extra microsecond to compilation. The larger varying case spends about 61.5 ms more at start. Its execution phase is much closer. A family compiler should be judged on avoided binding and lowering work and on retained storage. A faster multiplication instruction cannot address this gap.

### B · One plan can still do the same reduction N times

Use the same A and `B[i]=A[i]*2`. The direct C formula is `B[i]/SUM(B$1:B$N)` with N written out. In the control, set D1 to that SUM once and put `B[i]/$D$1` in C. Compare each C cell's `as_number().to_bits()` across the pair. All **9,920** initial pairs of numbers agreed across the five sizes and five repetitions. Both arrangements held **one** C plan at every size. The helper adds a cell and changes dependency, observation and publication structure. It is a diagnostic control, unsuitable as a general workbook rewrite.

| Rows | Direct total | Helper total | Direct step | Helper step | Direct finish | Helper finish |
|---:|---:|---:|---:|---:|---:|---:|
| 64 | 2.964 | 1.087 | 2.210 | 0.582 | 0.327 | 0.106 |
| 128 | 9.604 | 2.868 | 7.686 | 1.620 | 1.010 | 0.266 |
| 256 | 32.823 | 4.401 | 28.145 | 2.480 | 3.263 | 0.320 |
| 512 | 139.721 | 8.649 | 116.245 | 5.536 | 15.287 | 0.859 |
| 1,024 | 499.320 | 16.161 | 435.664 | 9.980 | 52.754 | 1.773 |

At 1,024, begin took 5.152 versus 4.007 ms. The direct total ranged from 459 to 611 ms after rounding. The growth is consistent with repeated scans. The roughly 31-fold ratio between the two total medians is an opportunity to investigate. The helper also makes many checks cheaper. No optimisation was installed.

### C · The edit and the cost of asking whether results are current

In a separate run create the same models and calculate once. Replace A1's 1 by 77 using `prepare_edit`, model `apply` and `commit_edit`. Time the next `begin_recalc`, `step` and `finish` from that state, excluding edit preparation and commit. Then, separately, time calling `validated_result` once for each C cell. Require every call to return a claim. Again alternate five pairs per size. All **9,600** edited pairs matched on raw C number bits. This compares two incremental runs, without establishing an independent Excel answer.

| Rows | Direct recalc | Helper recalc | Validate C, direct | Validate C, helper |
|---:|---:|---:|---:|---:|
| 128 | 8.733 | 1.091 | 0.886 | 0.031 |
| 256 | 35.719 | 1.956 | 3.707 | 0.103 |
| 512 | 148.415 | 4.645 | 14.899 | 0.257 |
| 1,024 | 596.006 | 7.781 | 87.197 | 0.572 |

The last direct validation phase varied from 71.257 to 211.187 ms. No conclusion should rest on its exact ratio. The separate public validation pass performs no new SUM calculation. Its growth is an independent reason to inspect evidence gathering. It is optional client work and is excluded from the recalc totals.

### Why the current structure allows this

The project already documented the graph side at [RECALC_CONTRACT.md 1462](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/docs/architecture/RECALC_CONTRACT.md#L1462). Its 10,000-row share-of-total example reduced 100,010,000 expanded relationships to 30,000 closure entries. The quoted 1.13 seconds at [RECALC_CONTRACT.md 1510](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/docs/architecture/RECALC_CONTRACT.md#L1510) was a debug start measurement. Do not compare it with release evaluation times above.

| Existing mechanism | Where to read | Consequence |
|---|---|---|
| Direct readers plus grouped rectangle, row, column and span membership | [E · recalc.rs 3783](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L3783), [E · recalc.rs 4377](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L4377), [E · recalc.rs 5524](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L5524) | A grouped relation can preserve logical reach and prerequisites without storing all pairs. Some filters still require individual treatment |
| Reader topology cache | [E · recalc.rs 4126](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L4126) and [E · recalc.rs 4157](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L4157) | Index, anchor, spill, definition and sheet/table state can justify schedule reuse. These keys do not describe current producer values |
| Actual range reads | [E · recalc.rs 6521](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L6521), [E · recalc.rs 6552](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L6552), [E · recalc.rs 6594](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L6594) and [E · recalc.rs 6716](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L6716) | What was requested, what was consumed, blank portions and permission to reuse a read matter |
| Evidence at evaluation | [E · recalc.rs 7094](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L7094), [E · contract.rs 1048](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/contract.rs#L1048) and [E · contract.rs 1114](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/contract.rs#L1114) | Repeated areas are deduplicated within a local calculation. Computing span versions can still walk the producer nodes, apply overlays and exclude the reader for each owner |
| Evidence at validation | [E · contract.rs 1002](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/contract.rs#L1002), [E · contract.rs 1485](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/contract.rs#L1485), [E · state.rs 1341](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/state.rs#L1341) and [E · recalc.rs 7238](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L7238) | Validation can walk the span again. Authored writes and observation ancestry deserve separate counters |

This is a source-based cost explanation to test with visit counts. The times do not apportion every cycle among range enumeration, arithmetic, ancestry, allocation and validation. The count of stamp lookups at [E · recalc.rs 7092](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L7092) alone misses the cost of a lookup that visits a thousand producers.

### Pilot 1 · An internal shared reduction with evidence

The aim is to give the engine the computational benefit of the helper while retaining the original workbook completely. There must be no new authored cell, dependency visible to an add-in, changed relative address, undo operation or saved formula. Use the existing graph and the existing reduction routine.

1. **Recognise a candidate after binding.** Look for the same ordinary aggregate over the same direct, finite, single-sheet rectangular range, in the same argument role, repeated outside the producer rectangle. Compare resolved identities, traversal order, operation policy, numeric target, provenance and relevant flags structurally. Count prospective consumers without pre-evaluating their arguments.
2. **Start with a narrow domain.** Dense, ready, finite numeric inputs from one immutable predecessor state. No circularity, reader overlap, spills, table overlays, boundary caches, hidden-row semantics, dynamic references, provider callbacks, observer requirements or iteration. Check eligibility once per candidate. An eligibility scan per consumer merely relocates the quadratic loop.
3. **Prepare a private point of reuse.** Let CalcEngine identify a consistent set of visible producer versions in this command, including already accepted in-command values. A workbook revision alone cannot identify that set. The first *actual* demand obtains a reduction and its read evidence. A skipped branch establishes no demand. If an input is still pending, initially bypass the optimisation entirely.
4. **Execute the same ordered fold.** Use CalcFml's original argument/read contract and the original implementation from the function layer. Preserve accumulation state and finalisation. Avoid reassociation, SIMD reductions across terms and summing partial totals. Independent output lanes can later run together if per-lane order is proved unchanged.
5. **Share the evidence for the common read.** Preserve the original region, read kind, exact consumed spans, versions, exclusions and applicable policy. Keep one immutable object plus a per-owner link carrying the logical source site and context. Reuse only when the view and reader-exclusion semantics coincide. No implication of validity follows from equal counts and maxima alone outside the existing validation protocol.
6. **Complete each owner independently.** Reattach the shared read where the original execution requested it. Keep numerator reads, division, errors, final faces, precision, obligations, placement, observations and publication local. Preserve each owner's edges even when physical work was shared. If a client requires individual physical read events and equivalent delivery has not been established, decline the optimisation.
7. **Validate once per coherent view.** First implement batch validation using an immutable snapshot and a memo for the common witness in that batch. For independent public calls, use a versioned region certificate only with a sound mutation/invalidation mechanism. Exiting a batch without such a mechanism ends reuse. Never put a permanent “already checked” bit on the object.
8. **Revoke on relevant change.** Test authored insertions into previously empty space, removed formulas, producer requirement changes, invalidations with equal output, changed spill ownership, mode switches and edits between snapshot and publication. The first implementation can expire every shared object at command end, retaining per-owner evidence in the current format until validated sharing is available.

If M readers consume N inputs, the desired physical work for a successful dense case is one ordered traversal plus O(M) links and divisions. The same ambition applies to certification *within a stable batch*. It excludes scheduler work, unavoidable output publication and any observer that genuinely requires M×N events. Instrument actual visits during start, evaluation, finish and client validation separately. A reduction that executes once and still performs M×N evidence visits is a partial success.

## 22 · Specialising the larger dependency evaluation

### Treat a region as a function, with CalcEngine retaining authority

A region is a selected set of existing nodes with an interface. Its inputs are references to values or facts it can request from outside, explicit parameters, binding assumptions and a permission to execute. Its outputs include the results of all observable cells, demands made while computing them and proposed effects delivered back to the original owners. Excel users and add-ins can inspect intermediate cells. A numerical output with no current reader can still be externally observable. Internalising a region never grants permission to delete those cells.

Construct regions by intersecting two analyses. An output-directed walk finds the backward slice ending at parameters and external reads. An edit-directed walk finds what those parameters could change. Their intersection is a candidate for specialised execution. The remainder of the output slice supplies base inputs. Unresolved dynamic reads must either extend that interface at runtime through the existing evaluator or end the region. Use a conservative refusal for the first version.

For each candidate store a recipe for the binding checks, a demand program, an exact fallback plan and a map from every residual site to an owner and original operation. Keep the engine's ordinary nodes, invalidation rules and commit path. Begin with single-owner calls to shared work inside an ordinary evaluation. Only later consider a region-wide dispatch that returns several owner proposals at once.

| Region shape | Static part | Dynamic part | First useful experiment |
|---|---|---|---|
| Copied column | Offset recipe, operand roles, repeated call site | Origin, tags, values, masks and publication | Compare scalar loop over prepared instances with a lane loop that bails out per exceptional lane |
| Identical reduction | Resolved input identity, ordered operation | Input versions, accepted state and real demand | §21 shared denominator |
| Growing prefix | Traversal recipe and potential prefix relation | Exact accumulator state and effect on changed suffix | Replay from checkpoints only if the reducer has a valid continuation law |
| Sliding window | Moving endpoints and an ordered input cursor | Values, error position and rounding state | Share address classification and traversal setup. Avoid subtract-out/add-in arithmetic |
| Repeated lookup | Bound area, search and coercion mode | Key, duplicates, comparison policy and revisions | Share an index carrying source positions, then reproduce first/last selection and error rules |
| Scenario table | Overrides' addresses, affected cone and target | Override values and private evaluation state | §22 plan-only pilot below |
| Named formula or lambda | Body, lexical slots and parameter roles | Captures, invocation, caller context and effects | Prepare the call frame without caching its returned value |

### One workbook through every stage

Combine the two pilots in a column of allocated costs. Put weights in B, a budget in F1 and a switch in F2. Two formulas in C read as follows. Assume controls, weights and budget are pure cells. Keep the error behaviour of the written formula.

```text
C7   =IF($F$2,(B7*1.15)/SUM(B$1:B$1000)*$F$1,0)
C8   =IF($F$2,(B8*1.20)/SUM(B$1:B$1000)*$F$1,0)
```

At entry, preserve both original expressions. The first pass identifies a common instruction sequence with two independent placements and a written-number slot. Resolve the local sheet and confirm the same fixed B rectangle under these placements. At runtime one instance supplies 1.15 and the other supplies 1.20. The following is an illustrative residual body. Each read or operation abbreviates the existing coercion, waiting, error and observation protocol. The slow path is always available.

```text
body(origin, writtenFactor, owner, view)
  decide the original IF test by requesting F2
  false   return the original literal 0
  error   return the control error
  true
    request B at this row
    multiply by writtenFactor
    at the original SUM demand, request the common ordered fold and evidence
    divide by that result
    request the budget under the original multiplication protocol
    multiply and propose this owner's answer
```

The residual body is a program reusable across edits. The ordered fold is a shared calculation reached at one site in the true arm. Its evidence is scoped to an accepted producer view. The division remains before the final multiplication. Even if F1 is common to all formulas, pushing it inside the denominator, hoisting its read out of the IF or combining it with the factor would require different arguments for correctness.

| Event in sequence | What to keep | What needs fresh work |
|---|---|---|
| F2 is false on open | Exact templates, family body and potential dependencies | Each demanded control and false result. No active SUM read from these sites |
| F2 becomes true | Same code | Check the current inputs. Produce the ordered reduction on first demand. Attach its evidence to each consumer |
| Change C7's literal to 1.12 | Body if the matcher accepts the new source, and unaffected placements | New exact identity, parameter and source map for C7. A command-local witness expires even when the B cells have not changed |
| Change B8 | Code, range recipe and unaffected bindings | Revoke the denominator evidence for all active readers. B8 is also C8's numerator. Keep both reasons |
| Replace B8 by an error | Structure if still applicable | Leave the finite-number fast path. Preserve the original error selection and actual read footprint |
| Change every weight to zero | Same ordered numeric recipe if eligible | Let the original division produce its prescribed error. Avoid a precomputed reciprocal |
| Insert a row in the middle of B | Only products whose placement and binding premises still hold | Let ordinary structural editing transform references, then rediscover the region and membership |

This example supplies an end-to-end test. Check the original and specialised paths after every event and after cancelling halfway through the switch to true. The engine may choose a different physical traversal. The accepted results, spill and error behaviour, observable execution and next-edit response must still agree.

### Pilot 2 · A real subgrid function already exists

Read [E · data_table.rs 52](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/data_table.rs#L52) and [E · data_table.rs 96](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/data_table.rs#L96). For a table result the implementation takes the override cells, queries their direct dependents, builds a dirty closure and constructs a `WhatIf` context with that affected set. It then uses the override directly, evaluates an affected formula, or asks for the base value. This is much closer to a sheet-defined function than a generic graph optimiser needs to invent.

Suppose an input I feeds `P = I*rate`, `Q = IF(I>0,P,0)`, and `R = Q+fee`. For scenarios I = −1, 0, 1 and 2, the shape of the potential affected set is stable. In a demand-driven invocation the first two may never require P. An eager topological execution of the whole cone could request a missing rate or call a UDF in a case where the ordinary calculation would not. Preserve the existing recursive demand behaviour.

**Phase 1.** Within one table calculation, memoise only the affected membership for identical override address sets and a valid topology view. Include the target and applicable table configuration when sharing a target-specific slice. Rebuild on structural, binding, dynamic-edge or visibility changes that affect membership. Keep values out of this cache.

**Phase 2.** Produce a demand program for the target with typed holes for the overrides. A base read remains a request through the existing view. Reuse the existing per-scenario memo including its in-progress state, waiting input, refusal, observer attribution and final empty-to-zero conversion. See [E · data_table.rs 124](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/data_table.rs#L124), [E · data_table.rs 165](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/data_table.rs#L165) and [E · data_table.rs 215](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/data_table.rs#L215). A scenario can share a program with the next scenario without sharing any invocation-local result.

**Phase 3.** Only after base-read validity is established, analyse whether a loop-invariant fragment can be evaluated once. Test a zero-input branch, a reference chosen by the override, a circular case, a pending predecessor and a volatile helper. Refuse cross-scenario value reuse until its semantics are independently justified. At [E · recalc.rs 7125](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L7125) current table and iteration execution deliberately sit outside the usual `FreshFor` guarantee. Reusing a plan must never silently upgrade this status.

Measure closure builds, affected nodes visited, base reads, actual formula evaluations, waits, memory per scenario and first versus subsequent scenario latency. In the first phase the expected improvement is fewer closure builds. If they are negligible, keep the simpler evaluator and concentrate on the denominator.

### Maintain the graph without corrupting demand

Keep these distinct relations, even when their storage is shared.

| Relation | Example question | How it changes |
|---|---|---|
| Possible dependency | Could this formula ever read B3 under this binding? | Formula, binding or structural change |
| Actual observation | Did this invocation consult B3, its contents, its existence or its spill extent? | On a successful change of observations, with provisional reads kept separate |
| Optimisation assumption | Could a selected fast plan be invalid if this table grows or an earlier name becomes visible? | The relevant binding, role, policy, schema or guarded property changes |
| Obligation to calculate | Must this node run or discharge work in this command? | An edit, explicit calculation, volatility or the command's roots and scope |
| Ownership and publication | Who can make this output visible, and with which other cells? | Active attempt, cancellation, spill arbitration, committed revision or session |

The relations have different polarities. An extra conservative potential edge may waste work or affect scheduling. Missing a real invalidation can change an answer. Inventing an *actual* read can itself be an observable error. An inactive branch can contribute a lexical policy without contributing a runtime read. Recording every possible input as having been consumed is no general solution.

For G1, give each supported edge an origin set or use independently maintained static and dynamic indexes. With S the static contribution, D the old dynamic contribution and D′ the replacement, the new effective index is `S ∪ D′`. Erasing all of D from `S ∪ D` before adding D′ loses `S ∩ (D ∖ D′)`. Extend the same discipline to multiple origins within a shared region. Reject a change in which an owner's contribution would fall below zero. Update the index and its associated observations atomically at the existing acceptance boundary.

For a grouped relation P×R in an acyclic schedule, an all-producers barrier is valid only if every reader in R truly has every indicated prerequisite for the relevant operation. A filter dependent on the producer-reader pair can invalidate the rectangle. Preserve self-edges. Ensure a reader with a direct and a grouped reason for the same predecessor is released once under the right condition. The current cycle path at [E · recalc.rs 4580](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L4580) and [E · recalc.rs 4695](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L4695) can expand groups before cycle analysis. Investigate auxiliary group vertices only for genuinely complete rectangles. Project reachability and strongly connected components back to real cells, then separately check cycle order, recovery and iteration. A proof of reachability alone cannot justify a different iteration order.

The repository already provides strong reference comparisons at [E · recalc.rs 8712](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L8712), [E · recalc.rs 8780](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L8780), [E · recalc.rs 8845](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L8845), [E · recalc.rs 9026](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L9026) and [E · recalc.rs 9089](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L9089). Reuse their expanded interpretations as small-model test oracles. Exercise a rectangle containing a reader, intersecting groups, one filtered pair, a spill that moves, a pending user call and a group entering an SCC.

### Compile recurring edits, with an exit back to ordinary work

Take a repeated price refresh affecting a contiguous input column. Precompute a program that resolves the changed interval, obtains the groups touched, intersects with the current requested scope, admits obligations, and dispatches to existing column or reduction bodies. Its fast assumptions might include fixed placements, absence of dynamic reference-changing calls and a particular reader topology. The numerical price data stays entirely dynamic.

A second edit can revoke an assumption. For instance, a table resize changes both membership and possible spill occupancy. Retire the affected preparation, re-enter the current scheduler and leave unrelated bodies reusable. A later refresh can rebuild the preparation lazily. Start by caching only the queries and their guards. Do not store a static list of future dirty nodes and assume it stays complete.

The existing rule at [RECALC_CONTRACT.md 30](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/docs/architecture/RECALC_CONTRACT.md#L30) requires discharge of admitted dirty or forced work. Returning the same value as before is insufficient. A new command can require an effect, successor evidence or a different scope even when the bits match. Preserve manual calculation, scoped reads, forced work, cancellation and pending work outside a restricted root set. A residual program is a way to meet an obligation more cheaply. It cannot change the obligation.

## 23 · The boundaries an optimiser must survive

### Reify unfinished work before optimising it

At a8d4dd30 I repeated F1 and B1 with fresh dynamic-form models under Fast, unlimited serial work. F1 returned 55 and then 100 on consecutive recalculations. B1 returned 6 and 6 on both, where the second range should sum 2 and 3. The public validator returned a claim for each observed target on each pass. These are targeted reproductions on the newer pin. The other December 20 findings retain their original status pending new tests.

For F1, the two lanes of `INDIRECT("B2:B3")*10` illustrate the difference between a deferred value and deferred computation. The first lane has become 50. The second lane is waiting for B3. If the residual data for that lane is simply “unread B3”, supplying 5 to the reduction yields 55. What remains is “read B3, multiply the supplied value by the saved 10 in this operand role, then present that lane to the reduction”. Read [F · eval/run.rs 3141](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/run.rs#L3141), [F · eval/run.rs 3230](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/run.rs#L3230) and [F · eval/run.rs 3339](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/run.rs#L3339) with that distinction in mind. Adding another cache above this path would make a wrong intermediate cheaper to reproduce.

A useful common abstraction is a **resumable operation** with the following explicitly represented parts.

| Part | Must survive a wait, a budget yield or a transfer to the ordinary evaluator |
|---|---|
| Location | Plan generation, block, instruction, call site and owner |
| Data | Live operands including written/computed provenance, argument cursor, result destination, shape, active and completed lanes |
| Control | Continuation operation, branch choice, child frame or callable environment, error and padding precedence |
| Reads | Requested and supplied inputs, exact consumed spans, absence facts and overlay identity |
| Effects | Which calls were admitted or issued, tokens, completed replies, volatile draws and observer position |
| Authority | Attempt, snapshot, requirement, cancellation and publication generation |

Most operations need only a small subset. Generate a live-slot map per suspension or fallback site. A fast arithmetic path should pay very little for a capability it never exercises. At an external call boundary, preserve the full protocol. An instruction with unresolved operands may be emitted as future work. It may never be replaced by one of its operands merely because that operand is the outstanding request.

A useful test harness fixes the read replies and host transcript. Run the same case without pauses, with a pause at every possible read, with one operation per quantum, and with a forced transfer to baseline at every allowed exit. Compare completed values, lane shapes, read order where contracted, argument identities, call counts, effects, work still outstanding and the next edit. Exercise F2 with a function-valued MAP child and F3 with the week context at [F · eval/run.rs 680](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/run.rs#L680) and call plumbing at [F · eval/run.rs 1892](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-fml/src/eval/run.rs#L1892). Reaching an optimisation budget is never a spreadsheet calculation error.

### Deoptimisation is a state-transfer problem

Before any observable action, a failed guard can simply select ordinary evaluation. After pure work, restart is legal only if no externally visible event or non-repeatable observation can be duplicated and the input view is still valid. After a host call, transfer control using the recorded state. On a pending reply, retain the exact token and destination. If the baseline cannot represent that state, do not create the optimised region across the call.

Example. A registered function receives a reference, reads one cell back through the host, then returns asynchronously. A registration change during the wait can revoke the plan for new callers. It does not justify executing the old call again. Route its completion through the existing token and acceptance protocol at [E · recalc.rs 8435](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/crates/calc-engine/src/recalc.rs#L8435). Respect the ordinary stale-completion policy. Never deliver it into another owner that happens to have equal arguments.

For volatile calls, the binding construct matters. Two uses of a name may demand two draws. Two uses of a stored LET local can reuse one draw. See [RECALC_CONTRACT.md 1310](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/docs/architecture/RECALC_CONTRACT.md#L1310). Eliminating dispatch for the call is separable from eliminating the call. Where worker replay already exists, let that mechanism retain its ownership of effects. Copying the residual body must not copy permission to consume the same reply.

### Treat the full add-in goal as a design constraint

The following are required distinctions for an eventual compatibility design. This table makes no claim of complete current coverage of these APIs.

| Family or mode | Potentially specialisable | Keep dynamic unless proved otherwise |
|---|---|---|
| Built-in with a precise contract | Argument roles, coercion recipe, lazy positions and dispatch | Data-dependent errors, actual references, masks and result provenance |
| Excel-DNA/XLL style registration | Validated type and marshalling descriptors, allowed thread class and wrapper selection | Caller, reference identity, coercion requests, missing/empty distinction, memory ownership, callbacks, invocation and current registration |
| VBA, automation, COM or other stateful host | Resolved route under versioned approval | Apartment or main-thread requirements, workbook context, ambient state, re-entry, errors and effects |
| Asynchronous add-in | Call preparation and continuation layout | Submission, cancellation, token, generation, reply and exactly the events the original protocol permits |
| RTD or other external stream | Topic construction recipe under its policy | Subscription identity and lifetime, observed sample, invalidation and refresh scheduling |
| Diagnostic, save-pin or restricted portable host | Explicit capability and refusal checks | Which operations are permitted, pinned view, unsupported results and audit trail |

Thread-safe and deterministic are different promises. A deterministic function can still inspect its caller. A pure scalar function can accept an argument that is expensive or effectful to evaluate. Introduce new optimisation privileges separately, with conservative defaults. Give a portable deployment a way to bind a provider, supply a recorded environment for controlled replay, or refuse a capability explicitly. A headless engine must never silently substitute a cached host answer for an unavailable provider.

### Bit-exact arithmetic sharply limits incrementalisation

The numerical goal demands an operational target. Fix Excel build and environment, calculation mode, argument provenance, traversal order, coercion, error precedence, intermediate rounding, target-specific operations and the point where formatting precision applies. The evaluator and specialiser must invoke the same definition of each primitive. A mathematically equivalent algorithm is acceptable only if observations match under the chosen contract.

Here is a counterexample to the algebra often used to maintain sums. In binary64 round-to-nearest, start a simple left fold over [2⁵⁴, 1]. The rounded sum is 2⁵⁴. Replace the first term by 0. Subtracting the old term from the saved result and adding the new one gives 0. A new fold over [0, 1] gives 1. This is a counterexample to the general optimisation rule, without assuming that a particular Excel build implements SUM by that simple fold. A compensated reducer may need more internal state, and finalised output can have lost information needed for continuation.

For a valid prefix optimisation require a law of the form `advance(advance(s,xs),ys) = advance(s,xs ++ ys)`, with *the full internal state s* and the same traversal and error order. `finish` is applied when taking a result. It must leave the saved state usable for later prefixes. Check for length-dependent algorithms, chunk alignment, category-sensitive coercion and early exits. A growing range may change the selected algorithm. Two adjacent prefixes need not be compatible states. A sliding window requires an additional deletion law. It does not follow from the prefix law.

For N1 and N2 (§08), separate an arithmetic result from its target-specific application of displayed precision and from its saved representation. Include the relevant style, format or policy evidence wherever it influences a value. A helper that rounds a denominator at a cell boundary could differ from an embedded expression. This is one reason the §21 helper is a control only. Probe zero signs, underflow, cancellation, one-ulp boundaries, text versus reference coercion, error mixtures, date systems and configured precision. Compare raw bits and typed errors at the boundary under test. Comparing formatted output alone cannot establish the goal.

### Portable execution and ownership

Use one semantic instruction set and target-specific implementations only where required. Run the prepared interpreter first on native and Wasm with equivalent recorded inputs. A local target may later choose a vector path or a native backend for a small pure region. Fallback is always the same semantic program under the same target. A fast-mode run is no evidence for bit parity under another mode.

A portable artefact should carry original formula identity, typed parameter schema, semantic and numeric versions, declared capabilities, binding recipes, guard set and the fallback program or its reproducible source. Re-resolve workbook handles and registrations on load. Exclude process pointers, live callbacks, pending tokens and unchecked claims about remote state. Tie memory lifetime to workbook and registration ownership, hold immutable bodies while invocations are alive, and bound the shared store by bytes. Eviction can cost time. It must never change an answer.

## 24 · A small formal programme for a changing compiler

The best immediate proof target is one transformation and one observation law. This extends the deferred-slot and dependency arguments of §§10–13. It can live beside the test corpus with no dependency from any Rust crate to Lean.

### A third checked experiment

Here an expression has static parameters, dynamic reads, natural numbers, addition and a lazy conditional. `run` returns a pair consisting of a result and the **ordered list of dynamic reads, including multiplicity**. `spec` substitutes the static parameters, folds literal additions and selects statically known arms. Its output may be executed even with a completely different parameter environment p. No residual parameter should affect the answer.

**Checked with Lean 4.29.1 via standard input.** The three theorems below passed. `#print axioms Residual.residual_ok` reported only `propext`. This is a proof about the displayed model. It does not verify Rust, the extraction of a formula, binary64 arithmetic, workbook mutation, suspension or the interpretation of Excel. The new lines below are a report exhibit, with no repository dependency.

```lean
namespace Residual
inductive E where
  | lit (v : Nat)
  | param (i : Nat)
  | read (i : Nat)
  | add (a b : E)
  | branch (c a b : E)

abbrev Obs := Nat × List Nat

def run (p d : Nat → Nat) : E → Obs
  | .lit n => (n, [])
  | .param i => (p i, [])
  | .read i => (d i, [i])
  | .add a b =>
    let x := run p d a
    let y := run p d b
    (x.1 + y.1, x.2 ++ y.2)
  | .branch c a b =>
    let x := run p d c
    let y := if x.1 = 0 then run p d b else run p d a
    (y.1, x.2 ++ y.2)

def plus : E → E → E
  | .lit i, .lit j => .lit (i+j)
  | a, b => .add a b

def choose : E → E → E → E
  | .lit i, a, b => if i = 0 then b else a
  | c, a, b => .branch c a b

def spec (s : Nat → Nat) : E → E
  | .param i => .lit (s i)
  | .read i => .read i
  | .lit i => .lit i
  | .add a b => plus (spec s a) (spec s b)
  | .branch c a b => choose (spec s c) (spec s a) (spec s b)

theorem plus_ok (p d : Nat → Nat) (a b : E) :
    run p d (plus a b) = run p d (.add a b) := by
  cases a <;> cases b <;> rfl

theorem choose_ok (p d : Nat → Nat) (c a b : E) :
    run p d (choose c a b) = run p d (.branch c a b) := by
  cases c with
  | lit i => by_cases h : i = 0 <;> simp [choose, run, h]
  | _ => rfl

theorem residual_ok (s p d : Nat → Nat) (e : E) :
    run p d (spec s e) = run s d e := by
  induction e with
  | add a b ha hb => simp only [spec, plus_ok, run, ha, hb]
  | branch c a b hc ha hb =>
    simp only [spec, choose_ok, run, hc, ha, hb]
  | _ => rfl
end Residual
```

Why use this toy? `branch (read 0) (lit 7) (lit 7)` cannot be replaced by `lit 7` under this observation law. The condition reads a cell. `branch (param 0) (read 1) (read 2)` can lose one arm after substitution since parameters in this model carry no observation. An Excel static parameter derived from a cell read would require a separate account of its evidence. Natural-number addition here illustrates how to transport an operator. No associativity or commutativity theorem is used to reorder it.

### Extend the theorem in small independently useful steps

| Next statement | Additional structure | Test that can disprove the implementation |
|---|---|---|
| Exact family filling reconstructs the bound source | Typed holes, slot equality constraints, origin, lexical evidence and a site renaming | Change a mixed axis or apply a family to a formula under a shadowing name |
| Specialisation preserves source and executed observations | Pair the original lexical summary with the residual program. Carry argument provenance at elimination sites | The dead CELL and XLOOKUP pairs in §20 |
| A fast path can return to baseline at every declared exit | A relation from residual state to ordinary frame, including live slots and replies already consumed | Inject a bailout after a read or after MAP issues a child |
| A shared witness entails each owner's original read predicate | Frozen view, identical request and traversal, reader independence and unchanged version premises | Insert a producer in an old blank, shift an overlay, or put one reader inside the range |
| A grouped dependency representation answers the same queries | Expanded relation plus a precise premise for filters and overlap | Exhaustively enumerate small rectangles and exclusions, compare with the existing expanded tests |
| A repair preserves the validity of future repairs | An invariant over the entire retained state, with a proof by induction over admitted edits | Flip an equal-valued branch, change the newly selected input, then change the old one |

With errors and pending operations, replace the simple result pair by an interaction model. Each step can request an input, issue a permitted call, wait, yield, propose publication or finish. Supply identical admissible replies to baseline and optimised runs. Internal pure steps may differ. Visible effects, re-entry, eligibility to commit and required order must agree. For parallel runs compare the contracted partial order and owner-specific sequences. Demanding identical physical event order where concurrency permits alternatives would overconstrain correct implementations.

### Check translations as well as proving passes

[Translation validation](https://weizmann.esploro.exlibrisgroup.com/esploro/outputs/conferenceProceeding/Translation-validation/993262143603596) provides a suitable division of labour. A fast, changing optimiser proposes a translation and a small explanation. An independent checker validates the particular output. [Rideau and Leroy's work on validating register allocation](https://xavierleroy.org/publi/validation-regalloc.pdf) is a helpful example of separating complex heuristics from the correctness argument. A proof of a checker applies only to its actual input language and acceptance criterion.

A first explanation can name the source subtree, residual subtree, rule, static premise, provenance map and fallback. The checker reconstructs the filled program for parameter extraction. For a constant operation it invokes or compares a separately specified primitive under the recorded target. For a branch it checks that the deciding fact is available without a forbidden observation and that lexical metadata remains. Unknown instructions or premises mean no approval for that translation. Keep an ordinary execution path available even when the checker has no rule.

Use three independent comparisons. First, compare the residual with the unoptimised Rust path to detect translator drift. Second, compare both with a small semantic model to catch shared implementation mistakes. Third, compare disputed behaviour with controlled Excel observations for the designated target. An Excel quirk can invalidate a clean mathematical rule. A validated wrong result such as F1 can invalidate an otherwise persuasive differential test against baseline.

Publish a replay case with the smallest workbook, original channel and text, target, change sequence, stable operation identities, guard decisions, consumed inputs, raw value bits and the two traces. Avoid embedding private provider data or whole customer documents. Generate synthetic reductions of failures. A small checked theorem without a tested bridge to the engine is still useful, provided that gap is explicit.

## 25 · Research bets specific to DNA Calc

I found close precedents for the components of the following ideas. I did not find an account that establishes these combinations for an editable Excel-compatible engine with add-ins and target-specific bit equality. They are hypotheses to test, with explicit reasons to abandon them. No priority claim is intended.

### 1 · Compile an explanation of what can change

For a prepared formula, specialise a second query. Given a proposed edit, return which products could cease to be valid and the earliest stage that must run again. Possible answers include “different parameter only”, “same operations with a new binding”, “new demand order”, “re-evaluate the numbers” and “same calculation, different publication or presentation”. An edit may require more than one answer.

For example, changing the multiplier from 1.15 to 1.16 should preserve the body. Moving the formula into Returns may change the table binding. Changing a format can change the number if precision as displayed is active. A compiler that can explain these distinctions is useful to a debugger, an audit application and an editor as well as the evaluator.

**Experiment.** Generate pairs of related edits from the assumptions actually collected. For every edit classified as harmless to a stage, rebuild that stage independently and check observational equivalence. Measure unnecessary rebuilds relative to full rebinding and the current engine. One unsound “safe” answer blocks the rule. A useful analysis may still return “unknown”.

### 2 · Choose Excel probes from the optimisations we want

Treat each proposed rewrite as a falsifiable conjecture. Start with the two programs the optimiser hopes to equate. Surround them by consumers that can expose a difference, including `ISREF`, `ROWS`, `INDEX`, `CELL`, arithmetic, implicit intersection, aggregation, a reference-receiving UDF and a spill target. Systematically vary whether each argument is written, computed, aliased through LET, supplied by a lambda, returned by a UDF or loaded through a file.

Prioritise cases where the current model predicts different outcomes under competing rules. Use Excel to discriminate. Minimise a counterexample while retaining the distinguishing context. Record the build, calculation state and capture route. A disagreement can reject an optimisation *and* teach the semantic catalogue a new observable distinction. The CELL example is a seed for this process.

**Experiment.** Compare a fixed budget of these paired probes with an equal budget of unconstrained formula generation. Measure distinct reproducible rule failures and reductions in unknown cases. Stop expanding a context when it generates equivalent evidence. Passing a finite campaign supports a scoped empirical claim, never a universal proof.

### 3 · Share the reason a result is valid

The shared denominator suggests a general inversion. Ask whether a thousand cell results have the same expensive *reason to remain valid*, even if every result differs. Represent that shared reason by a checked predicate over a region at a particular view. Each owner contributes its own remaining predicates, such as a numerator read or a spill precondition. Share the predicate evaluation only inside its validity domain.

This could help the host answer “is this viewport current?” without traversing the same producer rectangle for every visible cell. A common witness must not merge owner-specific evidence or keep whole previous workbooks alive. Investigate a compact immutable chain of shared subproofs with explicit ownership and invalidation. Prefer a flat shared object in the first experiment. Generalise only if real workloads show overlapping justifications beyond exact duplicate ranges.

**Experiment.** Compare independent checks, batch-local sharing and a versioned region index. Count actual producers traversed, stale acceptances after adversarial edits, retained bytes and time to invalidate after structural edits. Reject a persistent index if maintenance costs more than batch-local memoisation over the observed histories.

### 4 · Infer a callable interface from ordinary cells

Imagine selecting a cell giving the price of a loan and naming the interest rate, term and curve as inputs. Return a prepared calculation with typed inputs, visible outputs, an explicit list of ambient workbook reads and a list of required provider capabilities. The same object can drive interactive scenarios, a server-side batch, an Excel-DNA wrapper or a Wasm client with an appropriately bound environment. Leave the original workbook intact and retain a map back to its cells.

Partition inputs by what is *allowed* to vary. Some callers want a reproducible frozen scenario. Others want the latest curve but fixed loan terms. Another wants a portable program without Excel or live COM. The specialiser can say what it managed to freeze, what it still needs and why an environment is insufficient. Reading an undeclared sheet, earlier saved cache or add-in must become a visible requirement or a refusal. The borrowed precedents are sheet-defined functions, staged interpretation and change programs. A portable, Excel-observable dependency interface is the product hypothesis.

**Experiment.** Start with one pure valuation, one caller-sensitive add-in and one circular workbook. The pure case should agree with fresh recalculation on every scenario. The second must name and require its caller capability. The third should initially refuse extraction with the responsible cycle. Compare against cloning a workbook per scenario and against the ordinary what-if path.

### 5 · Stage the fast and the faithful paths together

For a supported numeric operation, test whether a cheap predicate can *prove for that particular input* that the faster implementation returns exactly the target bits. For instance, begin with a restricted integer addition domain where representability, coercion, signs, provenance and target normalisation have been established. Let the uncertain remainder use the target routine. Keep a counter of rejected cases and why.

The extension to transcendental functions is much harder. A small real-number error bound or correct rounding to the mathematical function may disagree with Excel's algorithm. There must be a reference target contract, a proof relating the two implementations under the predicate, and boundary probes against Excel. Until then, specialise only the surrounding data flow. Compare guarded and unguarded target execution including predicate cost. A low benefit or any target mismatch retires the rule.

## 26 · An implementation sequence with stopping rules

### Pay for specialisation from observed reuse

Let H be the expected number of remaining uses before invalidation. For one opportunity let C be build cost, G guard cost per use, p the chance of a successful guard, B baseline cost, R residual cost, F the extra cost of a failed guard beyond running baseline, and M a separately priced allowance for maintenance and retained memory. A simple first estimate of net benefit is

```text
H × [p × (B − R) − G − (1 − p) × F] − C − M
```

For a purely illustrative case with C = 300 µs, G = 0.1 µs, p = 0.9, B − R = 2 µs, F = 1 µs and M = 20 µs, the expected saving is 1.6 µs per use before the fixed costs. Break-even is 200 uses. A sheet with a hundred thousand copies easily clears that hurdle if the assumptions hold. A rapidly edited one-off may never do so. For a shared range, use number of *actual demands per stable view* instead of raw copy count. Include contention and memory limits as independent constraints.

Track successes by family and edit pattern, with ageing. Bound variants, total bytes, compilation time per command, inlined instructions, nested specialisation depth and outstanding builds. On repeated guard failure demote the site and wait for more stable evidence. Memoise a specialisation request before descending into it. Let a concurrent requester use the ordinary plan while the first builds a variant. Never charge interactive users an unbounded compilation pause or let cache pressure determine numerical behaviour.

### Suggested work packages

| Sequence | Deliverable to try | Evidence to proceed | Stop or retreat when |
|---|---|---|---|
| 0 · Baseline | Pair F1, B1, B2 and G1 with controls. Add §20 facet probes, the three §21 shapes and per-phase work counts | Agreement with the intended observations, reproducible disagreements isolated, no new cache masking a known defect | Any candidate relies on a disputed observation. Keep that case disabled |
| 1 · Passive analysis | Derive lexical summaries, typed family proposals and repeated range candidates in shadow mode | Counts of legal hits, miss reasons, matched live handles, measured potential reuse, no change to execution | Eligibility scans dominate startup or nearly all candidates require unsafe assumptions |
| 2A · Formula body | Enable one written numeric slot in a restricted scalar operand position with reconstruction checking | One shared body for the varying case, correct exact instances, fewer actual lowerings and no change to unique-formula acceptance | Approximate matching, excess retention or slower cold starts outweigh benefits |
| 2B · Regional evidence | Share an ordered direct denominator and its common read evidence in one stable view | Same outputs, calls, logical reads and obligations. Count producer visits across step, finish and validation | Work remains quadratic in an admitted path or a stale witness can be accepted |
| 2C · What-if preparation | Share affected membership, then the demand program for one input pattern | Same scenario outcomes, waits, error and observer ownership, fewer closure builds | Savings are negligible or current boundaries would need to claim additional validity |
| 3 · Resume and update | Common fallback maps, prepared edits and candidate prefix checkpoints | Budget invariance, cancellation and next-edit tests, demonstrated benefit over the existing scheduler | An exit would duplicate an effect or reuse an incomplete accumulator |
| 4 · Optional backend | Precomputed lowering snippets, then vector lanes or native code for proved hot regions | Benefit beyond the prepared interpreter on real histories, identical required outputs on portable targets | The backend adds an independent semantic implementation or loses reproducibility |

2A, 2B and 2C can be explored independently. For a team with capacity for one performance experiment I would fund **2B** first because the measured repeated traversal is large and survives warm edits. For one foundational change I would choose correct reification of suspended work, which is also an immediate correctness repair. For the first easy compiler win I would choose **2A**, which can be tested without changing dependency scheduling.

### The release comparison I would want to read

Replay cold open, unchanged calculation, one literal edit, a multi-cell paste, a scenario series, forced calculation, manual save, tab reordering, table resizing, name shadowing, add-in replacement and a volatile refresh. Include unique formulas, mixed anchors and the project's 100,000-formula target at [DNA_CALC_REIMPLEMENTATION_PLAN.md 328](https://github.com/DnaCalc/DnaCalc/blob/a8d4dd30e11470b7ce1e4c491b0c647855ae3644/docs/plan/DNA_CALC_REIMPLEMENTATION_PLAN.md#L328). Pair each proposed path with the current one under the same environment, alternate ordering, report distributions across machines and keep setup, evaluation, publication and external validation separate.

For correctness, retain exact typed outputs including error identity, array dimensions, spill ownership, reference and source-sensitive facets, target bits, scope discharged, dirty work remaining, observer events and host interactions. For cost, report semantic parses and lowerings, distinct handles and bytes, code variants, instruction dispatches, physical producer visits, logical demands, guards, exits, evidence visits, change-propagation time, retained memory, latency to first result and time to quiescence. A counter for cache hits is never the principal result.

A useful optional product feature follows almost for free if these records are designed well. Ask why C731 calculated, which instructions it shared, which inputs it actually read, which Excel rule prevented a simplification, and what would make its answer invalid. The engine should be able to reply in the language of the workbook. That is a demanding test of whether the compiler has made the calculation more intelligible as well as faster.
