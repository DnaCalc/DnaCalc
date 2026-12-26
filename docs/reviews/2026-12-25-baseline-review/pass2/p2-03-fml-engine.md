# Pass 2 Audit Report — Slice P2-03 (`calc-fml`, `calc-engine`, `calc-formula-kernel`, `calc-formula-host`)

**Scope Audited:**
- `DnaCalc/crates/calc-fml/src/{eval/*, syntax/parser.rs, callable.rs}`
- `DnaCalc/crates/calc-engine/src/{recalc.rs, lines.rs, span_memo.rs, read.rs, data_table.rs, state.rs, edit.rs}`
- `DnaCalc/crates/calc-formula-kernel/src/*`
- `DnaCalc/crates/calc-formula-host/src/{file.rs, session.rs, rtd.rs}`

**Finding Counts by Severity:**
- **CRITICAL:** 2
- **HIGH:** 4
- **MEDIUM:** 7
- **LOW:** 2
- **Total:** 15

---

## Findings

### **[CRITICAL] Unbounded 17-Billion-Cell Spill Check Loop & OOM on Self-Referential Whole-Sheet Formula (`=A:XFD`)** (`DnaCalc/crates/calc-fml/src/eval/run.rs:617-654, 828`)

- **Failure Mechanism:**
  1. Place a dynamic-array formula `=A:XFD` (or `=A1:XFD1048576` / `=1:1048576`) in cell `A1` on an empty sheet.
  2. `evaluate_slice` evaluates block 0 to `CoreRef::Reference(A1:XFD1048576)`.
  3. At `run.rs:819-831`, when `placed == true`, `spill_blocked_over_itself(&reader, reference, at)?` (`run.rs:828`) executes **before** `reader.values_filling(reference, fills)?` (`run.rs:831`), which is where `MAX_LIFTED_CELLS = 1 << 24` (`cells.rs:208, 371`) is enforced.
  4. Inside `spill_blocked_over_itself` (`run.rs:625-652`), `area.cell_count() > 1` and `area.contains(A1)` are both true, and `(rows, cols) = (1_048_576, 16_384)`. On an empty sheet, no cell other than `A1` blocks the spill, so the nested loops execute **17,179,869,183** iterations, calling `host.formula_blocks_spill(cell)` and `reader.value_of(&ReferenceLike::cell(cell))` cell-by-cell.
  5. Under `calc-engine`'s `Observed::read_cell` (`DnaCalc/crates/calc-engine/src/recalc.rs:8168-8179`), every single cell read also pushes entries into `footprint`, `value_reads`, and `blanks` (`Vec`s), exhausting hundreds of gigabytes of RAM while hanging CPU indefinitely from a 6-character formula.
- **Code Reference:**
  - `DnaCalc/crates/calc-fml/src/eval/run.rs:617-654` (`spill_blocked_over_itself`)
  - `DnaCalc/crates/calc-fml/src/eval/run.rs:819-832` (`evaluate_slice`)
  - `DnaCalc/crates/calc-fml/src/eval/cells.rs:208-213, 371` (`SharedReader::values_filling`, `MAX_LIFTED_CELLS`)
  - `DnaCalc/crates/calc-engine/src/recalc.rs:8162-8183` (`Observed::read_cell`)
- **Minimal Fix:**
  Check grid-edge overflow first (`spill_past_edge(at, *area)` -> `Ok(true)`) and reject areas exceeding `MAX_LIFTED_CELLS` (returning `EvalFault::NotModelled`) before scanning, AND replace the cell-by-cell loop in `spill_blocked_over_itself` with sparse area reads (`read_cells` / `read_area` over the sub-rectangles beside `at`, which skip `CellRun::Blank(len)` in O(1) without per-cell `value_of` calls or per-cell `footprint`/`value_reads` amplification).

---

### **[CRITICAL] Unbounded Cell-by-Cell Materialization of Untrusted `DataTable` and `ArrayFormula` Areas (17-Billion-Cell OOM / `IdAllocator` Panic)** (`DnaCalc/crates/calc-engine/src/state.rs:1108-1124`, `DnaCalc/crates/calc-engine/src/edit.rs:424-426, 585-604, 637-652`)

- **Failure Mechanism:**
  1. Neither `DataTable::new` (`calc-doc-model/src/definitions.rs:398-400`) nor `ArrayFormula::new` (`definitions.rs:36-38`) nor `calc-doc/src/load/sheet.rs:778, 808, 857` imposes a cell-count cap on `ref="..."` areas loaded from untrusted `.xlsx` files or `OpBatch` edits.
  2. A ~70-byte XML tag `<c r="B2"><f t="dataTable" ref="B2:XFD1048576" dt2D="1" r1="A1" r2="A2"/></c>` passes `DataTable::new` (which only checks `first.row() > 1 && first.column() > 1`).
  3. On workbook open, `EngineState::new(inputs)` (`state.rs:1108-1124`) loops over every `(row, column)` in `table.area()` (`17,178,804,225` cells), calling `issue_node_id(state.node_ids())`, `state.record_node(id, at)`, and `state.pending.insert(id)` for every single cell — immediately triggering an OOM abort or panicking at `state.rs:2573` (`ids.issue().expect("every node ID slot is live or retired")`) when `u32` node slots are exhausted.
  4. Similarly, authoring or editing a large `SetDataTable` or `SetArray` (e.g., `<f t="array" ref="A1:XFD1048576">1</f>`) causes `prepare_edit` to insert every cell of `table.cells()` into `after: BTreeMap` (`edit.rs:424-426`) and collect every cell of `area` into `filled: Vec<CellKey>` (`edit.rs:590-597, 638-645`) (~274 GB allocation -> instant OOM abort). `rounded_again` (`edit.rs:947-950`) also loops over every cell of every published spill area when `displayed_precision` is enabled and styles change.
- **Code Reference:**
  - `DnaCalc/crates/calc-engine/src/state.rs:1108-1124, 2572-2574` (`EngineState::new`, `issue_node_id`)
  - `DnaCalc/crates/calc-engine/src/edit.rs:424-426, 585-604, 637-652, 947-950` (`prepare_edit`, `rounded_again`)
  - Upstream unchecked constructors: `DnaCalc/crates/calc-doc-model/src/definitions.rs:36, 398-400`; `DnaCalc/crates/calc-doc/src/load/sheet.rs:778, 808, 857`
- **Minimal Fix:**
  Enforce a bounded maximum cell count on `DataTable` and `ArrayFormula` areas at model/load boundaries (or return a typed `PrepareError` / refused binding when exceeding a safe threshold), and replace dense `Vec<CellKey>` expansion in `edit.rs:590-604, 637-652` with area-level `dependents_of_area` queries (matching `InputSeed::Spill` at `edit.rs:566`) instead of materializing every cell coordinate in `area`.

---

### **[HIGH] Parallel Recalculation Nondeterminism & False `NotModeled` Refusals Due to Unpropagated `CALL_DEPTH_LIMIT` TLS and Default Worker Stacks** (`DnaCalc/crates/calc-engine/src/recalc.rs:3248-3252, 3348-3364`, `DnaCalc/crates/calc-fml/src/eval/run.rs:232-246, 3586-3594`)

- **Failure Mechanism:**
  1. Production hosts (`apps/dnacalc/src/lib.rs:370-373`, `apps/dnacalc/src/serve.rs:188`) create a thread with a 256 MB stack and invoke `calc_host::use_deep_stack_evaluation()`, which sets thread-local `CALL_DEPTH_LIMIT = EXCEL_CALL_DEPTH (32_768)` (`calc-fml/src/eval/run.rs:232-246`).
  2. When multi-threaded recalculation is enabled (`state.threads > 1`), `parallel::evaluate_level` (`recalc.rs:3348-3364`) spawns `locals.len() - 1` worker threads via `std::thread::scope`, distributing chunks of `CHUNK = 32` formulas dynamically via `cursor.fetch_add(CHUNK, Ordering::Relaxed)` (`recalc.rs:3305`).
  3. Spawned worker threads start with fresh thread-locals (`CALL_DEPTH_LIMIT = MAX_CALL_DEPTH = 64`) and the default OS thread stack size (1–2 MB), NOT 256 MB.
  4. When a formula containing recursive `LAMBDA` or nested defined-name calls of depth 65..8,191 lands on a spawned worker thread, `Run::check_depth()` (`run.rs:3586-3594`) returns `Err(EvalFault::NotModelled { construct: "LAMBDA calls or defined names nested more deeply than this package evaluates", .. })`.
  5. `evaluate_with` wraps `EvalFault::NotModelled` as `Ok(Attempt::Done(Done { result: FormulaResult::NotModeled(..), .. }))`, and `run_level` (`recalc.rs:3249`) immediately stages and publishes that `NotModeled` refusal without replaying on the owner thread!
  6. Meanwhile, if the exact same formula is grabbed by the owner thread (`locals.first_mut()` at `recalc.rs:3362-3363`), it executes with `CALL_DEPTH_LIMIT = 32_768` and publishes the true Excel calculated value (or `#NUM!`). Thus parallel recalc nondeterministically violates both Excel parity and the documented invariant at `recalc.rs:2963` (*"The values published are those of the one-thread route"*).
  7. *(Note: `calc_func::trace` and `calc_engine::schedule_trace` TLS are also not inherited by worker threads, silently dropping trace records for worker-evaluated formulas.)*
- **Code Reference:**
  - `DnaCalc/crates/calc-engine/src/recalc.rs:2963, 3248-3252, 3302-3364` (`parallel::run_level`, `parallel::evaluate_level`)
  - `DnaCalc/crates/calc-fml/src/eval/run.rs:224-246, 3586-3594` (`CALL_DEPTH_LIMIT`, `set_call_depth_limit`, `Run::check_depth`)
  - `DnaCalc/crates/calc-host/src/lib.rs:319-325` (`use_deep_stack_evaluation`)
  - `DnaCalc/apps/dnacalc/src/lib.rs:370-373`
- **Minimal Fix:**
  Do **not** blindly copy `CALL_DEPTH_LIMIT = 32_768` into default-stack `scope.spawn` workers (that would cause native stack-overflow aborts on 1–2 MB worker stacks). Instead, capture `let owner_depth = calc_fml::call_depth_limit();` before `std::thread::scope`; inside a spawned worker (`worker_depth < owner_depth`), if `evaluate_with` produces a depth-limit `NotModeled` refusal (identify via a dedicated `EvalFault` variant or helper predicate), convert the worker result to `Ok(Attempt::NeedsOwner)` so `run_level` replays only those deep formulas on the 256 MB owner thread.

---

### **[HIGH] Unbounded Native Stack Recursion in Data Table What-If Evaluation (`WhatIf::outcome`)** (`DnaCalc/crates/calc-engine/src/data_table.rs:443-461, 463-536, 585-608, 733`)

- **Failure Mechanism:**
  1. Standard workbook recalculation evaluates formula dependency chains iteratively in topological order (`work.order`), safely handling chains of thousands of formulas (`A2=A1+1, A3=A2+1, ..., A2000=A1999+1`).
  2. When a `TABLE()` data table substitutes `A1` and evaluates `A2000`, `WhatIf::outcome` (`data_table.rs:443-461`) evaluates affected dependencies recursively on the native Rust call stack:
     `WhatIf::outcome(F_n)` -> `WhatIf::evaluate(F_n)` (`:453`, allocating `EvalScratch`, `SnapshotCatalog`, `WorkbookReader`, `FormulaEvaluationContext`) -> `calc_fml::evaluate` (`:520`) -> `WhatIfReader::read_area` (`:671`) -> `what_if.value(F_{n-1})` (`:733`) -> `WhatIf::outcome(F_{n-1})` (and likewise via `changed_in` -> `filled_in` -> `self.outcome` at `:600`).
  3. There is **zero** recursion depth limit on `WhatIf::outcome`. Each hop consumes several kilobytes of native stack frame; a legitimate chain of a few hundred to a few thousand dependent cells behind a `TABLE()` input overflows the thread stack and aborts the process (`SIGSEGV` / `STATUS_STACK_OVERFLOW`), especially on 1 MB Windows main threads and `wasm32`.
- **Code Reference:**
  - `DnaCalc/crates/calc-engine/src/data_table.rs:438-461` (`WhatIf::value`, `WhatIf::outcome`)
  - `DnaCalc/crates/calc-engine/src/data_table.rs:463-536` (`WhatIf::evaluate`)
  - `DnaCalc/crates/calc-engine/src/data_table.rs:585-608, 733` (`WhatIf::filled_in`, `WhatIfReader::read_area`)
- **Minimal Fix:**
  Either evaluate `Affected` nodes iteratively in topological order (reusing the engine's existing SCC/topological ordering before evaluating the table formula cell) or enforce a strict recursion depth counter on `WhatIf` that returns a typed `NotModeled` refusal (`refusal("data table substitution depth")`) well below stack exhaustion (or pre-evaluate `affected` bottom-up iteratively with a fallback depth cap for dynamic `INDIRECT`/`OFFSET` edges).

---

### **[HIGH] `InvokeExpr` Bypasses `MAX_FUNCTION_NESTING = 64` in Formula Parser** (`DnaCalc/crates/calc-fml/src/syntax/parser.rs:664-666, 812-816, 861-872`)

- **Failure Mechanism:**
  1. `Parser::enter_call` (`parser.rs:861-872`) enforces Excel's `MAX_FUNCTION_NESTING = 64` limit only for `SyntaxKind::CallExpr` (`parser.rs:812-815`, decremented at `Resume::Call` `:380`).
  2. Postfix invocations (`SyntaxKind::InvokeExpr` at `parser.rs:664-666`, e.g., `(f)(...)` or `LAMBDA(x,x)(...)`) push `Resume::Invoke` and start `Rule::ArgumentList` **without** calling `enter_call` or incrementing `self.call_depth`.
  3. Consequently, a formula like `=LET(f,LAMBDA(x,x),(f)((f)((f)(... 200 times ... (1)))))` or `=LAMBDA(x,x)(LAMBDA(x,x)(... 200 times ...))` keeps `call_depth <= 1`, produces **zero** parser diagnostics, passes `check_entry`, and compiles with arbitrarily deep nested calls well beyond Excel's 64-level nesting limit.
- **Code Reference:**
  - `DnaCalc/crates/calc-fml/src/syntax/parser.rs:372-386` (`Resume::Invoke`, `Resume::Call`)
  - `DnaCalc/crates/calc-fml/src/syntax/parser.rs:656-673` (`Parser::parse_postfix_from`)
  - `DnaCalc/crates/calc-fml/src/syntax/parser.rs:812-816, 861-872` (`Parser::parse_primary`, `Parser::enter_call`)
- **Minimal Fix:**
  Increment `self.call_depth` (and check `MAX_FUNCTION_NESTING`) when pushing `Resume::Invoke` at `parser.rs:665`, and decrement `self.call_depth` when handling `Resume::Invoke` at `parser.rs:372` (using the `LParen` token span for the diagnostic).

---

### **[HIGH] Parallel Recalculation (and Single-Thread Pinning) Strips `CallableTable`/`ReferenceHandles`/`RtdConnector` from Database Functions (`D*`) Whose Criterion Calls a UDF or RTD** (`DnaCalc/crates/calc-engine/src/recalc.rs:3313-3330, 8507-8518`, `DnaCalc/crates/calc-fml/src/eval/run.rs:5144`)

- **Failure Mechanism:**
  1. `parallel::evaluate_level` (`recalc.rs:3313-3330`) checks only `instance.plan().has_user_calls()` (`calc-fml/src/eval/mod.rs:310-316`, which scans only static `Instruction::UserCall` in the formula's own blocks) to decide whether a formula returns `Ok(Attempt::NeedsOwner)`. All other formulas evaluate inside `evaluate_level` with `functions = None, references = None, rtd_connector = None` (`recalc.rs:3325-3327`).
  2. Database functions (`DSUM`, `DCOUNT`, `DAVERAGE`, `DGET`, etc.) compile criterion-range formulas dynamically at evaluation time inside `Callables::criterion` (`calc-fml/src/eval/run.rs:5144`: `compile_criterion(&formula, self.run.functions, &labels)`). Their own `CompiledPlan` has `has_user_calls() == false`.
  3. Under multi-threaded recalculation (`state.threads > 1` with level size `>= parallel_minimum.level`), any `D*` formula whose criterion cell calls a registered VBA/XLL/JS UDF or `RTD` evaluates with `self.run.functions == None`. `compile_criterion` cannot resolve the UDF, silently yielding `#NAME?` or a `NotModeled` compile refusal, which `run_level` (`recalc.rs:3249`) stages and publishes as the formula's answer (violating single-thread parity at `recalc.rs:2963`).
  4. Furthermore, even on the single-threaded path (`recalc.rs:8507-8518`), `local.references` and `local.rtd_connector` are only populated when `instance.plan().has_user_calls()` is `true`, so a `D*` criterion calling a UDF that needs `ReferenceHandles` or `RTD` loses those services even on one thread.
- **Code Reference:**
  - `DnaCalc/crates/calc-engine/src/recalc.rs:3312-3330` (`parallel::evaluate_level`)
  - `DnaCalc/crates/calc-engine/src/recalc.rs:8487-8518` (`evaluate_with`)
  - `DnaCalc/crates/calc-fml/src/eval/mod.rs:310-316` (`CompiledPlan::has_user_calls`)
  - `DnaCalc/crates/calc-fml/src/eval/run.rs:5116-5163` (`Callables::criterion`)
- **Minimal Fix:**
  Add a `CompiledPlan::evaluates_dynamic_criteria()` (or include database-function calls in `needs_owner_services()` when `state` has registered functions / RTD connector) so `evaluate_level` routes `D*` formulas to `Attempt::NeedsOwner` whenever user functions or RTD are registered, and populate `local.references`/`local.rtd_connector` in `evaluate_with` for such formulas as well.

---

### **[MEDIUM] Signed `i64` Overflow Panic on User Cell Entry Numbers with `i64::MAX`/`i64::MIN` Exponent** (`DnaCalc/crates/calc-formula-kernel/src/entry.rs:353-358`)

- **Failure Mechanism:**
  1. A user or untrusted payload enters `"1e9223372036854775807"` (`1e` + `i64::MAX`, 21 chars) or `"0.000001e-9223372036854775808"` (`i64::MIN`) into `interpret_entry` / `read_entry_in`.
  2. `is_plain_number` (`entry.rs:298-331`) accepts it as `true` and calls `typed_number(text)` (`entry.rs:338-371`).
  3. At `entry.rs:353-355`, `exponent.trim_start_matches('+').parse::<i64>()` **succeeds** with `i64::MAX` (bypassing the `unwrap_or_else` clamp to `i64::MAX / 4`).
  4. Line 357 executes `let point = i64::try_from(whole.len()).ok()? - i64::try_from(leading).ok()? + exponent;` with unchecked `+`. Since `whole.len() == 1`, `leading == 0`, and `exponent == i64::MAX`, `1_i64 + i64::MAX` overflows `i64` -> **panics in debug builds** (`attempt to add with overflow`) and wraps to `i64::MIN` in release builds. (The author used `saturating_sub` on the very next line `:358`, confirming overflow was intended to saturate.)
- **Code Reference:**
  - `DnaCalc/crates/calc-formula-kernel/src/entry.rs:338-371` (`typed_number`, specifically lines 353-358)
- **Minimal Fix:**
  Replace line 357 with saturating arithmetic:
  ```rust
  let point = i64::try_from(whole.len())
      .ok()?
      .saturating_sub(i64::try_from(leading).ok()?)
      .saturating_add(exponent);
  ```

---

### **[MEDIUM] Unbounded Native Stack Recursion in `spelled_reference_is_range` on Chained Sheet Qualifiers** (`DnaCalc/crates/calc-fml/src/eval/legacy.rs:278-297`)

- **Failure Mechanism:**
  1. `Parser::parse_primary` (`parser.rs:763-811`) parses chained sheet qualifiers `=A!A!A!...!A1` iteratively in a loop and wraps them via `qualify()` (`parser.rs:1073-1106`) into arbitrarily deep nested `SyntaxKind::QualifiedReferenceExpr` nodes with **zero** parser diagnostics (4,000 qualifiers fit in 8,003 chars, under Excel's 8,192-char limit; direct calls to `display_legacy_formula` or `explicit_legacy_intersections` have no length cap at all).
  2. While `Readback::visit` caps its depth at 128 (`legacy.rs:354`) and `takes_spill_mark` uses an iterative `while` loop (`legacy.rs:624`), `spelled_reference_is_range` (`legacy.rs:284-286`) recurses directly on `SyntaxKind::QualifiedReferenceExpr` with **no depth limit**.
  3. Reachable both during formula compilation (`compile.rs:565`: `indirect_spill_anchor` -> `Readback::visit` -> `spelled_reference_is_range` on `OFFSET`/`INDEX` formulas) and during formula display (`legacy.rs:647`: `display_legacy_formula` on `=@A!A!...!A1`). Deep nesting overflows the native stack.
- **Code Reference:**
  - `DnaCalc/crates/calc-fml/src/eval/legacy.rs:278-297` (`spelled_reference_is_range`)
  - `DnaCalc/crates/calc-fml/src/eval/legacy.rs:377, 647` (callers)
  - `DnaCalc/crates/calc-fml/src/eval/compile.rs:564-567` (`compile_analyzed_as` -> `indirect_spill_anchor`)
- **Minimal Fix:**
  Unwrap `SyntaxKind::QualifiedReferenceExpr` iteratively with a `while` loop (matching `takes_spill_mark` at `legacy.rs:624`) inside `spelled_reference_is_range`.

---

### **[MEDIUM] RTD Connection Queue Corruption & Permanent Lease Leak on Part/F9/Trace Evaluations in `calc-formula-host`** (`DnaCalc/crates/calc-formula-host/src/session.rs:1352, 1389-1393, 1448-1458`, `DnaCalc/crates/calc-formula-host/src/rtd.rs:61-70, 98-119`)

- **Failure Mechanism:**
  1. `Session::calculate_text_with_mode` (`session.rs:1352`) creates `let recording = if trial { None } else { self.rtd.recording() };` which clones `self.rtd.connected` (`Rc<RefCell<Vec<...>>>`, `rtd.rs:88-93`) and passes it as the live `RtdConnector` (`session.rs:1392`) even when evaluating a part for F9, trace, or conditional formatting (`formula != self.formula`).
  2. If that part calls `RTD(...)` on a new topic `T2`, `Recording::connect` (`rtd.rs:61-70`) connects `T2` on the underlying RTD server and pushes `(T2, lease2, seq2, val2)` into `self.rtd.connected`.
  3. At `session.rs:1450`, `if recording.is_some() && formula == self.formula` is **false**, so `self.rtd.finish(...)` is skipped.
  4. Two invariants break simultaneously:
     - **State corruption:** `(T2, lease2, seq2, val2)` remains queued in `self.rtd.connected` and is silently admitted into `self.rtd.ledger` and `self.rtd.admissions` the next time `self.formula` is calculated (`rtd.rs:104-107`), directly violating `session.rs:1448-1449` (*"a part evaluated for F9 or the trace reads the inputs but changes none of the session's connection state"*).
     - **Permanent lease leak:** `T2` was connected on the real RTD server (`self.inner.connect`), yet `(T2, lease2)` is never recorded in `self.rtd.reads` or `self.rtd.unread`, so the host never learns to disconnect or retire `lease2`.
- **Code Reference:**
  - `DnaCalc/crates/calc-formula-host/src/session.rs:1352, 1389-1393, 1448-1458` (`Session::calculate_text_with_mode`)
  - `DnaCalc/crates/calc-formula-host/src/rtd.rs:54-72, 88-119` (`Recording::connect`, `SessionRtd::recording`, `SessionRtd::finish`)
- **Minimal Fix:**
  Only pass `.with_rtd_connector(recording)` when `formula == self.formula` (for F9/trace/part evaluations where `formula != self.formula`, pass `.with_external_inputs(&self.rtd.ledger)` **without** a live `RtdConnector` so already-admitted topics read cleanly and unconnected topics cannot mutate or leak live RTD server connections).

---

### **[MEDIUM] `publish_ready` Omits `inputs.edition() != work.edition` Check & Leaves Prefix Half-Published Without Failing on Invalid Certificate** (`DnaCalc/crates/calc-engine/src/recalc.rs:3393-3398, 3496-3501, 3557-3591`)

- **Failure Mechanism:**
  1. **Missing `edition` guard:** `begin_recalc` snapshots `work.edition = inputs.edition()` (`recalc.rs:2086`), and both `step` (`recalc.rs:2440`) and `finish` (`recalc.rs:3648`) reject mismatched `ModelRoot` instances via `inputs.edition() != work.edition`. However, `publish_ready` (`recalc.rs:3393-3398`) checks only `inputs.revision() != work.revision`, omitting `inputs.edition() != work.edition`. Passing a distinct `ModelRoot` snapshot that happens to share the same `AuthoredRevision` (e.g., revision 0 or a forked lineage) passes the guard and mutates `state` using foreign array definitions and certificate checks.
  2. **Half-published unprovable prefix:** The contract at `recalc.rs:3373` states: *"An unprovable prefix stops the command before any later callback can enter."* During a fence prefix flush (`flush = Some(segment)`), candidates are validated and **immediately installed into `state`** inside the same loop (`recalc.rs:3447-3556`). If prefix node `A` validates and mutates `state` (`changes.len() == 1`), and prefix node `B` fails validation (`blocked_prefix = Some(at)` at `:3498`), line `3557` (`if changes.is_empty()`) is **false**: `work.failure` is NOT set, `A` remains installed in `state`, and `publish_ready` returns `Some(ValueDelta)` with `work.fence_flush` still `Some(segment)`.
- **Code Reference:**
  - `DnaCalc/crates/calc-engine/src/recalc.rs:3371-3401` (`publish_ready` guards)
  - `DnaCalc/crates/calc-engine/src/recalc.rs:3447-3591` (`publish_ready` install loop & `blocked_prefix` handling)
  - Contrast: `recalc.rs:2440` (`step`), `recalc.rs:3648` (`finish`)
- **Minimal Fix:**
  1. Add `|| inputs.edition() != work.edition` to the supersession guard in `publish_ready` (`recalc.rs:3394`).
  2. Validate all `in_prefix` candidates **before** mutating `state`; if any prefix candidate is unprovable, set `work.failure = Some(RecalcFailure::InvalidCertificate { at })` and return `None` without installing a partial prefix.

---

### **[MEDIUM] `CallableTable::register_rtd`, `register_fetch_route`, and `register_import_route` Leak Slots and Leave Replaced Route Handles Live** (`DnaCalc/crates/calc-fml/src/callable.rs:767-807`)

- **Failure Mechanism:**
  1. `register_rtd` (`:769-770`), `register_fetch_route` (`:786-787`), and `register_import_route` (`:799-800`) remove previous registrations by calling `self.entries.retain(|_, held| held.provider.as_deref() != Some(provider));` without clearing `self.slots[held.handle.slot as usize] = None`.
  2. Contrast with `replace` (`:411`), `set_provided_by` (`:639`), and `admitted` (`:705`), which all null out removed slots so `resolve(old_handle)` returns `None`.
  3. Because `self.slots` still holds `Some(old_rc)` and `self.generations[slot]` still matches `old_handle.generation`, any retained `CompiledPlan` carrying an old `CallableHandle` continues invoking the **replaced/revoked** `FetchRoute` or `ImportRoute` (e.g., bypassing a tightened network/import policy), and every replaced `Rc<dyn FetchRoute>`/`Rc<dyn ImportRoute>` is permanently leaked in `self.slots`.
- **Code Reference:**
  - `DnaCalc/crates/calc-fml/src/callable.rs:369-374` (`CallableTable::resolve`)
  - `DnaCalc/crates/calc-fml/src/callable.rs:767-807` (`register_rtd`, `register_fetch_route`, `register_import_route`)
- **Minimal Fix:**
  Clear removed slots inside the `retain` closure (as `admitted` does at `callable.rs:704-708`):
  ```rust
  self.entries.retain(|key, held| {
      let keep = held.provider.as_deref() != Some(provider);
      if !keep {
          self.slots[held.handle.slot as usize] = None;
          self.descriptors.remove(key);
      }
      keep
  });
  ```

---

### **[MEDIUM] `WhatIfReader` Silently Drops `WorkbookReader`-Local `ReadDenial`s, Downgrading Typed Refusals to `MissingInput`** (`DnaCalc/crates/calc-engine/src/data_table.rs:663-665, 679-684, 711`)

- **Failure Mechanism:**
  1. In `WhatIfReader::read_area` (`data_table.rs:679-755`), reads of non-overridden cells go through a short-lived local `let mut base = WorkbookReader::new(what_if.view, what_if.uncomputed);`.
  2. When `base.read_area(...)` encounters a cell whose denial is recorded only on `base.denial` (not `view.boundary`) — e.g., a PivotTable cell whose refresh failed (`read.rs:2073-2077, 2266-2270`, setting `ReadDenial { construct: "pivot refresh", owner: "dc-8wp" }`) or a denied cached observation (`read.rs:1958-1962`) — `base` emits `CellRun::Missing` and is then dropped when `WhatIfReader::read_area` returns.
  3. Immediately afterward, `calc-fml` (`eval/cells.rs:175, 257, 330, 428`) calls `reader.read_denial()`, invoking `WhatIfReader::read_denial` (`data_table.rs:663-665`):
     `WorkbookReader::new(self.what_if.view, self.what_if.uncomputed).read_denial()`.
  4. That fresh `WorkbookReader` always has `self.denial == Cell::new(None)`, so the typed `ReadDenial` is silently lost and `calc-fml` reports a generic `EvalFault::MissingInput { cell }` instead of `EvalFault::NotModelled { construct: "pivot refresh", owner: "dc-8wp" }`.
- **Code Reference:**
  - `DnaCalc/crates/calc-engine/src/data_table.rs:658-684, 711` (`WhatIfReader::read_denial`, `WhatIfReader::read_area`)
  - `DnaCalc/crates/calc-engine/src/read.rs:1958-1962, 2073-2077, 2266-2270, 2508-2512` (`WorkbookReader::read_denial` & denial sites)
- **Minimal Fix:**
  Add `denial: Cell<Option<calc_fml::ReadDenial>>` to `WhatIf<'a>` (or `WhatIfReader`), propagate `if let Some(d) = base.read_denial() { self.what_if.denial.set(Some(d)); }` after every `base.read_area` / `base.spill_extent`, and return `self.what_if.denial.get().or_else(|| ...)` from `WhatIfReader::read_denial`.

---

### **[MEDIUM] `Session::republish` Silently Drops Entire Local VBA Module on a Single Name Collision** (`DnaCalc/crates/calc-formula-host/src/session.rs:690-696`)

- **Failure Mechanism:**
  1. A Formula Explorer session loads a local VBA module containing functions `FuncA` and `FuncB` (`self.vba_module`).
  2. The host later calls `session.set_user_functions(owner_table)` where `owner_table` defines `FuncA` (e.g., from an XLL or XLAM add-in).
  3. `Session::republish` (`session.rs:694`) executes `let _ = table.add_from(module);`. Because `CallableTable::add_from` (`callable.rs:557-563`) is atomic/all-or-nothing, the single collision on `FuncA` causes `add_from` to fail before inserting **any** function from `module`.
  4. Both `FuncA` and unrelated `FuncB` vanish silently from `self.functions` (evaluating `=FuncB()` now returns `#NAME?`), even though `self.module_sources` still reports the module as loaded and `self.project` (`session.rs:696-707`) registers per-function so only colliding names are shadowed.
- **Code Reference:**
  - `DnaCalc/crates/calc-formula-host/src/session.rs:690-711` (`Session::republish`)
  - `DnaCalc/crates/calc-fml/src/callable.rs:557-581` (`CallableTable::add_from`)
- **Minimal Fix:**
  Iterate `module.registrations()` and register each non-colliding function individually (mirroring lines 696-707 for `self.project`), preserving non-colliding local VBA functions and their descriptors.

---

### **[LOW] Lock-Poisoning `.expect()`/`.unwrap()` Cascades in Pure Recalc Caches & Counter Inflation in `Lines::admit`** (`DnaCalc/crates/calc-engine/src/lines.rs:59, 67, 78, 92-94, 98, 103`, `span_memo.rs:122, 134, 147, 159, 177, 185`, `read.rs:1297, 1308, 2736, 3315-3316`)

- **Failure Mechanism:**
  1. **Poisoning cascades:** `Lines` (`lines.rs:49, 51`), `Line` (`read.rs:2736`), `SpanMemo` (`span_memo.rs:114`), and `Progress::observations` (`read.rs:1180`) are all internal per-recalculation caches whose locks are acquired via `.expect(...)`/`.unwrap()`, including in cleanup/reset methods (`Lines::forget`, `SpanMemo::clear`, `SpanMemo::drop_meeting`). If a worker thread panics while holding a lock (e.g., `line.lock()` held across `self.read_on` at `read.rs:2736-2744`) and an embedding host catches the unwind, every subsequent call on that `RecalcWork` cascades into a secondary poison panic (unlike `AffectedSets::held` at `data_table.rs:223`, which recovers via `PoisonError::into_inner`). *(Note: lock acquisition order across `Lines`, `Line`, `SpanMemo`, `observations`, and `AffectedSets` was verified acyclic — no deadlock.)*
  2. **Non-rolling-back counter in `Lines::admit`:** `self.held.fetch_add(more, Ordering::Relaxed) + more <= MOST_CELLS` (`lines.rs:93`) unconditionally adds `more` to `self.held` even when rejecting, and uses unchecked `+` on `prev + more`. A single large rejection permanently inflates `self.held`, and repeated rejections on 32-bit `wasm32` risk `usize` overflow/wraparound.
- **Code Reference:**
  - `DnaCalc/crates/calc-engine/src/lines.rs:59, 67, 78, 92-94, 98, 103`
  - `DnaCalc/crates/calc-engine/src/span_memo.rs:122, 134, 147, 159, 177, 185`
  - `DnaCalc/crates/calc-engine/src/read.rs:1297, 1308, 2736, 3315-3316`
- **Minimal Fix:**
  Recover from `PoisonError` by clearing the poisoned cache (`unwrap_or_else(|e| { let mut g = e.into_inner(); g.clear(); g })`), and replace `Lines::admit` with a CAS loop (`fetch_update`) that only commits `prev.checked_add(more)` when `<= MOST_CELLS`.

---

### **[LOW] Unbounded `SessionRtd::admissions` Queue & Unbounded F9 `formula_literal` Array String Expansion** (`DnaCalc/crates/calc-formula-host/src/rtd.rs:140-146`, `DnaCalc/crates/calc-formula-kernel/src/parts.rs:125`, `display.rs:71-90`)

- **Failure Mechanism:**
  1. `SessionRtd::admit` (`rtd.rs:138-146`) pushes every accepted `RtdAdmission` (including a cloned `CalcValue`, which may be an array or large string) into `self.admissions: Vec<RtdAdmission>` with no cap. If a host calls `Session::update_rtd` continuously without periodically draining `Session::take_rtd_admissions()`, memory grows without bound.
  2. In `calc-formula-kernel::parts::evaluate_part` (`parts.rs:125`, used for F9 sub-expression evaluation), `display::formula_literal(&value)` (`display.rs:71-90`) formats the entire array result into a single `String` without the `MAX_STEP_LITERAL_CELLS` (`64`) / `MAX_STEP_LITERAL_BYTES` (`1024`) guard enforced by `value_for_step_value` (`parts.rs:420-423`). Pressing F9 on a formula returning a large array (e.g., `=SEQUENCE(1000, 10000)`) allocates a multi-hundred-MB literal string far exceeding Excel's 8,192-character formula limit.
- **Code Reference:**
  - `DnaCalc/crates/calc-formula-host/src/rtd.rs:121-148` (`SessionRtd::admit`)
  - `DnaCalc/crates/calc-formula-kernel/src/parts.rs:104-128, 400-429` (`evaluate_part`, `value_for_step_value`)
  - `DnaCalc/crates/calc-formula-kernel/src/display.rs:45-92` (`formula_literal`)
- **Minimal Fix:**
  Bound `formula_literal` (or `evaluate_part`) to Excel's formula text limit (`FORMULA_MAX_UTF16_CODE_UNITS`, returning `Err("array too large for formula text")`), and cap or ring-buffer `SessionRtd::admissions` (or only record admissions when observed/tracked).

---

## Cross-Crate Assumptions (For Pass 3 Verification)

1. **`calc-doc` / `calc-doc-model` -> `calc-engine` (`DataTable` & `ArrayFormula` bounds):** `calc-engine` (`state.rs:1108-1124`, `edit.rs:424-426, 590-604, 637-652`) assumes `DataTable::area()` and `ArrayFormula::area()` are small enough to iterate cell-by-cell and allocate one `NodeId` / `CellKey` per cell. **Pass 2 already verified this assumption is VIOLATED** by `calc-doc/src/load/sheet.rs:778, 857` and `calc-doc-model/src/definitions.rs:36, 398` (Finding #2 above).
2. **`calc-doc` -> `calc-formula-host` (`file::open` coordinate invariants):** `calc-formula-host/src/file.rs:165` checks `*row > grid::ROWS || *column > grid::COLUMNS` and then calls `CellKey::new(sheet, *row, *column).expect("a cell of the grid")`, assuming `calc_doc::read_session` never emits `row == 0` or `column == 0`.
3. **`calc-fml::reference::read_cells` / `read_cells_with` -> `calc-fml::eval::cells`:** `SharedReader::values_filling` (`cells.rs:229, 240`), `values_of_lazily` (`cells.rs:306, 319`), and `ReaderCells::read_area` (`cells.rs:405-406`) perform unchecked slice indexing `cells[offset as usize + index]` and `CellKey::new(...).expect(...)`, assuming `read_cells` / `read_cells_with` strictly validate that every `ReferenceReader` run stays within `area` and covers exact row-major offsets without overflowing `area.cell_count()`.
4. **`calc-fml` / `calc-func` -> `calc-engine` (`Observed::read_area_by` `RefCell` non-reentrancy):** `Observed::read_area_by` (`recalc.rs:7999-8027`) holds `self.observer.borrow_mut()` across `sink(run)` (`:8025`). This assumes no `ReferenceReader::read_area` sink closure (in `calc-fml::eval::cells` or `calc-func` kernels) can re-entrantly invoke `EvaluationObserver` (`Instrument::called`/`evaluated`/`resolved`/`returned`) or another `Observed::read_area_by` (which would panic with `BorrowMutError`).
5. **`calc-host` / desktop apps -> `calc-engine` (`use_deep_stack_evaluation` + `set_threads`):** `calc-host/src/lib.rs:323` and `apps/dnacalc/src/lib.rs:371-373` assume `use_deep_stack_evaluation()` applies to the entire workbook recalculation, whereas `calc-engine`'s `parallel::evaluate_level` spawns default-stack workers with default `CALL_DEPTH_LIMIT = 64` (**VIOLATED**, Finding #3 above).
6. **`calc-func` kernels -> `calc-fml` (`Callables` & `EvalContinuation` re-entrancy / stack depth):** `calc-fml/src/eval/run.rs` (`Callables::slice` / `call`, `lifted_lazy`, `invoke_slice`) assumes built-in resumable/higher-order kernels (`MAP`, `REDUCE`, `SCAN`, `BYROW`, `BYCOL`, `MAKEARRAY`, `GROUPBY`, `PIVOTBY`, `D*` functions) bound their internal iteration/allocation sizes and do not invoke `CallableInvoker::call` recursively without going through `prepare_closure` (which checks `RECURSION_BUDGET` and `check_depth`). Verify in Pass 3 that `MAKEARRAY(1048576, 16384, ...)` and nested `MAP`/`REDUCE` inside `calc-func` enforce array size caps before allocating `Vec`s.
7. **Host callers (`calc-host`, `dna-onecalc-desktop`) -> `calc-formula-host::Session` (`ExternalReturns` & `RtdConnector` non-reentrancy):** `SessionRtd::Recording::connect` (`rtd.rs:61-69`) borrows `self.queue.borrow_mut()` after `self.inner.connect(...)` returns (safe against re-entrancy *during* `connect`), while `SessionRtd::finish` (`rtd.rs:104`) holds `borrow_mut()` only for `std::mem::take`. Pass 3 should verify that host `RtdConnector` / `ExternalReturns` implementations cannot re-entrantly borrow `Session` on the same thread (e.g., via Windows message pump / COM STA re-entrancy inside `ExternalReturns::await_return` or `idle`!).
8. **Host callers -> `calc-engine` (`EngineState` single-writer + `ModelRoot` lineage consistency):** `calc-engine` assumes `commit_edit` is paired with the exact `ModelRoot::apply` result of the same `OpBatch` and that `ModelRoot::edition()` uniquely distinguishes snapshot lineages (violated in `publish_ready`, Finding #9 above).
9. **Host callers -> `calc-fml::CallableTable` (thread affinity & security policy):** `CallableTable` is `!Send`/`!Sync` (`Rc<dyn UserFunction>`), confining user-callable execution to the owner thread; `parallel::evaluate_level` (`recalc.rs:3313-3318`) relies on `CompiledPlan::has_user_calls()` being complete — **Pass 2 verified this is VIOLATED for `D*` database criterion formulas** (Finding #6 above). Pass 3 should also verify whether `INDIRECT` or any other dynamic evaluation route can reach user callables or host services on worker threads.
