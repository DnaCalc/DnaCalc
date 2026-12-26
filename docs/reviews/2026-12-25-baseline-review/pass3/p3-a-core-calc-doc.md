# Pass 3 Audit Report — Seam 3A: Core Calculation & Document Pipeline

**Scope:** Concurrency, Async, TLS, Value Propagation, and Cross-Boundary Contract Audit across `calc-value` ↔ `calc-func` ↔ `calc-fml` ↔ `calc-engine` ↔ `calc-doc` / `calc-xml` / `calc-doc-model` ↔ `calc-formula-host` / `calc-host` / desktop & C-FFI hosts (plus `CalcVBA/crates/calcvba-ovba` CFB/OVBA seam).  
**Method:** Read-only verification of all 24 Cross-Crate Assumptions from Pass 2 (`audit_pass2_dnacalc_calcfunc.md`, `p2-02-calc-doc-xml-verdict.md`, `p2-03-fml-engine.md`) and direct caller/callee path tracing across production source code (`#[cfg(test)]` excluded).

---

## Summary of New / Confirmed Cross-Boundary Findings

| Severity | Count | Key Themes |
|---|---:|---|
| **CRITICAL** | 1 | Uncapped 17-billion-cell (`~550 GB`) & `2.5B`-cell (`~80 GB`) materialization + 32-bit `wasm32` overflow/panic in `MAP`, `REDUCE`, `SCAN`, and `PIVOTBY` |
| **HIGH** | 4 | VBA-reachable stale-node OOB panic + stack overflow + duplicate-`xmlns` corruption (`calc-host` ↔ `calc-xml`); `excel_overflow_number()` `NaN` swallowed by `f64::max` causing premature iterative convergence (`calc-value` ↔ `calc-engine`); `GEOMEAN` `+Inf` contract break (`calc-func` ↔ `calc-fml` ↔ `calc-engine`); uncapped `REGEXREPLACE` text published into `calc-engine` enabling cross-cell exponential OOM & silent cache loss on save |
| **MEDIUM** | 3 | C-library FFI entry points (`calc-ffi-functions`) invoke x87 inline assembly without masking/clearing host x87 `FPSW`; unvalidated public `WorkbookOp::SetTextSources` / `CellEdit::TextSources` panics `calc-doc::save::sheet`; non-atomic direct disk writes in `dna-onecalc-desktop` & leaked temp file on write error in `dna-calc-desktop` |
| **LOW** | 1 | `c_api_macros::marked` bit-packs workbook mark into `SheetId::generation() >> 12`, colliding after 4,096 sheet generations |
| **Total** | **9** | *(Plus 2 Pass 2 cross-boundary HIGH findings re-verified with additional context below)* |

**Pass 2 Cross-Crate Assumption Tally (24 total):**
- **VERIFIED:** 10
- **PARTIAL:** 6
- **VIOLATED:** 8

---

## Cross-Boundary & Concurrency Findings

### 1. **[CRITICAL] Uncapped Range & Cross-Product Materialization in `MAP`/`REDUCE`/`SCAN`/`PIVOTBY` Causes 550 GB OOM and 32-Bit `wasm32` Panic** (`DnaCalc/crates/calc-func/src/catalogue/lambda_helpers.rs:114-124, 219, 250-256`; `DnaCalc/crates/calc-func/src/catalogue/grouping.rs:1580-1614`)

- **Failure Mechanism:**
  Directly violates Pass 2 Fml/Engine Assumption #6 (that `calc-func` higher-order kernels cap allocation sizes before allocating `Vec`s).
  1. **Whole-sheet range materialization (`lambda_helpers.rs:120-124`):** When a source argument to `MAP`, `REDUCE`, or `SCAN` is a single-area reference (`one_area`), `source_items` bypasses `kit::grid` (and its `GRID_LIMIT` guard) and unconditionally executes:
     ```rust
     let (rows, cols) = (area.row_count() as usize, area.column_count() as usize);
     let cells = (0..rows * cols).map(|k| cell_of(area, k / cols, k % cols)).collect();
     ```
     - **Trigger:** `=MAP(A:XFD,LAMBDA(x,x))`, `=REDUCE(0,A:XFD,LAMBDA(a,v,a+v))`, or `=SCAN(0,A:XFD,LAMBDA(a,v,a+v))` (20-character valid formulas, `1_048_576 × 16_384 = 17,179,869,184` cells).
     - **64-bit impact:** Attempts to allocate a `Vec<CalcValue>` of **17.18 billion elements (~550+ GB)** before running a single LAMBDA iteration -> instant OOM abort.
     - **32-bit `wasm32` impact:** `rows * cols` (`2^20 * 2^14 = 2^34`) overflows `usize` — panics in debug builds; in release wraps modulo $2^{32}$ to `0`, returning `cells.len() == 0` with `shape = { rows: 1_048_576, cols: 16_384 }`. `HelperTask::advance` (`lambda_helpers.rs:613`) then calls `array(self.shape, ...)` -> `CalcArray::new(shape, cells).expect("one cell per item of the shape")` (`lambda_helpers.rs:219`) -> **deterministic panic crashing the browser WASM runtime**.
  2. **Uncapped cross-product shape in `MAP` (`lambda_helpers.rs:250-255`):** Even if individual inputs are bounded (`<= GRID_LIMIT`), `map_task` computes `let count = shape.rows * shape.cols;` across heterogeneous shapes with no `checked_mul` and no `GENERATED_CELL_LIMIT` check.
     - **Trigger:** `=MAP(A:A,1:1,LAMBDA(x,y,1))` (`1_048_576 × 1` and `1 × 16_384` -> `shape = 1_048_576 × 16_384` -> 17.18 billion iterations/allocations on 64-bit, or 32-bit `usize` wraparound to `0` + `expect()` panic on `wasm32`).
  3. **Uncapped row × column outer product in `PIVOTBY` (`grouping.rs:1580`):**
     ```rust
     let mut cells = vec![vec![Vec::with_capacity(width); columns.len()]; row_lines.len()];
     ```
     - **Trigger:** `=PIVOTBY(SEQUENCE(50000),SEQUENCE(50000),SEQUENCE(50000),SUM)` (all inputs 50,000 cells, well below `GENERATED_CELL_LIMIT = 1 << 20`). Creates `50,001 × 50,001 = 2.5 × 10^9` inner `Vec`s (**~80+ GB OOM**).
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/catalogue/lambda_helpers.rs:114-124` (`source_items`), `:218-220` (`array`), `:250-256` (`map_task`)
  - `DnaCalc/crates/calc-func/src/catalogue/grouping.rs:1580-1614` (`pivotby`)
  - *(Note: `MAKEARRAY` at `lambda_helpers.rs:427-434` properly enforces `GRID_ROWS`/`GRID_COLS` and `rows.checked_mul(cols).filter(|c| *c <= GENERATED_CELL_LIMIT)`, and `BYROW`/`BYCOL` iterate `<= MAX_ROWS`/`MAX_COLUMNS`.)*
- **Minimal Fix:**
  - In `source_items` (`lambda_helpers.rs:120`): reject `area.cell_count() > super::kit::GRID_LIMIT` with `Err(site.not_modelled(Some(index)))` (or iterate lazily over `GridArea` in `HelperInput` without materializing `Vec<CalcValue>`).
  - In `map_task` (`lambda_helpers.rs:254`): compute `(shape.rows as u64).checked_mul(shape.cols as u64).filter(|&n| n <= GENERATED_CELL_LIMIT as u64)` before constructing `HelperTask`, returning `Err(site.not_modelled(None))` on overflow/limit breach.
  - In `pivotby` (`grouping.rs:1580`): validate `(row_lines.len() as u64).checked_mul(columns.len() as u64).and_then(|n| n.checked_mul(width as u64)).filter(|&n| n <= GENERATED_CELL_LIMIT as u64)` before allocating `cells`, returning `Err(site.not_modelled(None))`.

---

### 2. **[HIGH] VBA-Reachable Stale `CustomXMLNode` Out-of-Bounds Panic, Stack Overflow, and Duplicate-`xmlns` Workbook Corruption (`calc-host` ↔ `calc-xml`)** (`DnaCalc/crates/calc-host/src/automation/custom_xml.rs:141-143, 468, 495, 515, 525, 552-580, 599, 684-733`; `DnaCalc/crates/calc-xml/src/tree.rs:226-228, 292-325, 339-361, 370-403`)

- **Failure Mechanism:**
  Directly violates Pass 2 CalcDoc Assumption #4 across the `calc-host` VBA Automation ↔ `calc-xml::XmlTree` seam.
  1. **Stale `CustomXMLNode` out-of-bounds panic:** `open_item` (`custom_xml.rs:688-690`) re-parses `item.tree` from `part.content` whenever `item.content != part.content`. If a VBA macro holds a `CustomXMLNode` handle `n` pointing to a node near the end of a built-in part (e.g., `coreProperties` built by `built_in_parts` at `custom_xml.rs:789-802`, where `<dc:creator>Alice</dc:creator>` has a child text node, making `id = 15`), and then clears a document property (`Workbook.BuiltinDocumentProperties("Author") = ""`), `built_in_parts` emits `<dc:creator/>` (one fewer node, shrinking `tree.nodes.len()` to `<= 15`). Any subsequent property or method on `n` (`n.Text`, `n.BaseName`, `n.XML`, `n.NodeValue`, `n.Delete`, `n.RemoveChild`) invokes `item.tree.node(id)` (`custom_xml.rs:468, 495, 515, 525, 599`) -> `calc-xml/src/tree.rs:227` (`&self.nodes[id as usize]`) -> **immediate out-of-bounds panic** crashing the host process.
  2. **VBA-reachable stack overflow abort:** A VBA macro loop `For i = 1 To 5000: n.AppendChildNode "a": Set n = n.LastChild: Next` calls `custom_xml.rs:576` -> `insert()` -> `XmlTree::insert()` (which enforces no depth cap), immediately followed by `custom_xml.rs:721` -> `written(&item.tree)` -> `tree.xml(DOCUMENT)` -> recursive `XmlTree::write()` (`tree.rs:370-403`), overflowing the native/WASM stack and aborting the process.
  3. **VBA-reachable duplicate-`xmlns` XML corruption:** Calling `root.AppendChildSubtree "<b xmlns=""urn:old""/>"` on a root in default namespace `urn:new` parses `b` with `declared = [("", "urn:old")]`, then `insert()` -> `bind()` (`tree.rs:360`) unconditionally pushes a second `("", "urn:old")` entry onto `b.declared`. `custom_xml.rs:721` (`written(&item.tree)`) immediately writes `<b xmlns="urn:old" xmlns="urn:old"/>` into `part.content` and commits malformed XML into the workbook package (failing XML re-parse on subsequent reload).
- **Code Reference:**
  - `DnaCalc/crates/calc-host/src/automation/custom_xml.rs:141-143` (`insert`), `:468, 495, 515, 525, 599` (unchecked `item.tree.node(id)`), `:552-580` (`AppendChildNode`/`AppendChildSubtree`), `:684-692` (`open_item`), `:721` (`written`)
  - `DnaCalc/crates/calc-xml/src/tree.rs:226-228` (`XmlTree::node`), `:292-325` (`XmlTree::insert`), `:339-361` (`XmlTree::bind`), `:370-403` (`XmlTree::write`)
- **Minimal Fix:**
  - Add checked `XmlTree::get(&self, id: u32) -> Option<&XmlNode>`, reject ancestor cycles and nesting depth `> 256` in `XmlTree::insert`, and update existing `(prefix, uri)` entries in place in `XmlTree::bind` instead of pushing duplicates.
  - Replace all unchecked `item.tree.node(id)` calls in `custom_xml.rs` with `item.tree.get(id).ok_or_else(failed)?`.

---

### 3. **[HIGH] Iterative Calculation Convergence Silently Swallows `excel_overflow_number()` `NaN` Deltas via `f64::max`** (`DnaCalc/crates/calc-engine/src/recalc.rs:7011-7016, 7070-7090`)

- **Failure Mechanism:**
  Discovered by tracing Pass 2 CalcFunc Assumption #4 (`CalcValue::excel_overflow_number` qualified `NaN` propagation into `calc-engine`).
  1. `NotModeled::publishable` (`calc-engine/src/result.rs:171`) explicitly permits `CalcValue::excel_overflow_number()` (whose `CoreValue::Number` payload is IEEE `NaN`, qualified by `ValueMetadata::ExcelOverflow`) to be staged and published in cells.
  2. At the end of each iterative recalculation pass, `recalc.rs:7011-7016` measures maximum cell change across all cyclic/downstream nodes using `change_between(before, after)` reduced by `.reduce(f64::max)`:
     ```rust
     // recalc.rs:7011-7016
     change_between(before, after)
     ...
     .reduce(f64::max);
     if work.passes >= work.iteration.max_iterations()
         || change.is_none_or(|change| change < work.iteration.max_change())
     ```
  3. Inside `change_between` (`recalc.rs:7077-7078`), when either `before` or `after` is `excel_overflow_number()` (`a.as_number()` / `b.as_number()` returns `Some(NaN)`):
     ```rust
     (Some(x), Some(y)) => (x - y).abs(), // produces f64::NAN!
     ```
  4. In Rust, `f64::max(0.0, f64::NAN)` implements IEEE 754 `maxNum`, returning **`0.0`** and **silently discarding the `NaN` delta** whenever *any* other node in the iterative sweep had a finite delta (e.g., `0.0`).
  5. **Trigger:** Workbook with iterative calculation enabled (`max_change = 0.001`), where cyclic cell `A1` stays `1.0` (`change = 0.0`) while cyclic/downstream cell `A2` jumps from `1.0` to `ROUND(1.7976931348623157E+308 * 2, -308)` (`excel_overflow_number()`, `change = NaN`). `.reduce(f64::max)` returns `Some(0.0) < 0.001`, so the engine **prematurely terminates iteration with `IterationStop::Converged`** even though `A2` just jumped to overflow.
- **Code Reference:**
  - `DnaCalc/crates/calc-engine/src/recalc.rs:6995-7035` (iteration convergence check), `:7070-7090` (`change_between`)
  - `DnaCalc/crates/calc-engine/src/result.rs:171` (`NotModeled::publishable`)
- **Minimal Fix:**
  Handle `is_excel_overflow()` explicitly in `change_between` (returning `Some(0.0)` only when both are `excel_overflow_number` with identical bit patterns, and `Some(f64::INFINITY)` otherwise) and use a NaN-safe maximum reducer:
  ```rust
  .reduce(|a, b| if a.is_nan() || b.is_nan() { f64::INFINITY } else { a.max(b) })
  ```

---

### 4. **[HIGH] `GEOMEAN`'s `+Inf` Breaks `calc-func` ↔ `calc-fml` ↔ `calc-engine` Contract (Typed `NotModeled` Refusal on Publish & Unqualified `f64::INFINITY` Leak Inside Expressions)** (`DnaCalc/crates/calc-func/src/catalogue/statistics.rs:406-410`; `DnaCalc/crates/calc-engine/src/result.rs:171`; `DnaCalc/crates/calc-value/CONTRACT.md:19-23`)

- **Failure Mechanism:**
  Traced Pass 2 CalcFunc Assumption #4 end-to-end across all downstream crates.
  1. `calc-func`'s `GEOMEAN` (`statistics.rs:408`) intentionally returns `Ok(CalcValue::number(f64::INFINITY))` for the measured Excel overflow case (1,061×0.25, 1×0.5, 38×1), violating `calc-value/CONTRACT.md:19-23` (*"infinities never"*).
  2. **At `calc-engine` publication boundary (`result.rs:171`):**
     ```rust
     CoreRef::Number(number) => number.is_finite() || value.is_excel_overflow(),
     ```
     Because `CalcValue::number(f64::INFINITY)` is neither finite nor `is_excel_overflow()`, `NotModeled::publishable` **refuses** `=GEOMEAN(...)` as `FormulaResult::NotModeled { refusal: NotModeled::Result(Number(inf)), .. }` (and `SpillOutcome::publishable_value` at `spill.rs:98-105` rejects any dynamic array containing it). In `calc-verdict`, this counts as a hard refusal/failure.
  3. **Inside compound expressions (`calc-func` → `calc-fml`):** When `GEOMEAN(...)` is not the top-level result (e.g., `=GEOMEAN(...)*0`, `=GEOMEAN(...)-GEOMEAN(...)`, `=ISNUMBER(GEOMEAN(...))`), the unqualified `f64::INFINITY` bypasses `publishable` and flows into `calc-fml` and other `calc-func` kernels that assume all unqualified numbers are finite — producing unqualified `NaN`s (`inf * 0`) or unexpected downstream behavior.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/catalogue/statistics.rs:406-410` (`GEOMEAN`)
  - `DnaCalc/crates/calc-engine/src/result.rs:161-182` (`NotModeled::publishable`)
  - `DnaCalc/crates/calc-engine/src/spill.rs:98-105` (`SpillOutcome::publishable_value`)
  - `DnaCalc/crates/calc-value/CONTRACT.md:19-23`
- **Minimal Fix:**
  Either introduce an explicit `ValueMetadata` qualification for Excel's `GEOMEAN` overflow value (mirroring `excel_overflow_number`, and handle it consistently in `CONTRACT.md`, `NotModeled::publishable`, `calc-host/src/save.rs:205`, and `calc-func/src/format/mod.rs`), or route `excel_geomean` through `out_with_subnormal` (`#NUM!`) so unqualified `f64::INFINITY` never crosses the `calc-func` boundary.

---

### 5. **[HIGH] Uncapped `REGEXREPLACE` Output (`> 32,767` UTF-16 Units) Published Into `calc-engine` Cells Enables Cross-Cell Exponential OOM and Silent Cache Drop on Save** (`DnaCalc/crates/calc-func/src/catalogue/text_format.rs:1111-1118`; `DnaCalc/crates/calc-engine/src/result.rs:172`; `DnaCalc/crates/calc-host/src/save.rs:209`)

- **Failure Mechanism:**
  Traced Pass 2 CalcFunc Assumption #5 across `calc-func` → `calc-fml` → `calc-engine` → `calc-host` → `calc-doc`.
  1. `REGEXREPLACE` (`text_format.rs:1111-1118`) returns `CalcValue::text(ExcelText)` with no length cap (`replace.rs:488`).
  2. `calc-engine/src/result.rs:172` (`NotModeled::publishable`) accepts `CoreRef::Text(_) => true` with **no check against `EXCEL_TEXT_MAX_UTF16_CODE_UNITS` (32,767)**, committing arbitrarily large strings into `EngineState` cell values and spill arrays.
  3. **Cross-cell exponential memory bomb:** Even if single-call `REGEXREPLACE` outputs moderate expansions (e.g., 1,000×), chaining just 4 worksheet cells (`A1="a"`, `A2=REGEXREPLACE(A1,"a",REPT("a",1000))`, `A3=REGEXREPLACE(A2,"a",REPT("a",1000))`, `A4=REGEXREPLACE(A3,"a",REPT("a",1000))`) amplifies string length to $1000^3 = 10^9$ chars (**~4 GB** in `EngineState` and `calc-func` intermediates) and feeds oversized strings into downstream `FILTERXML` / `REGEX*` cells.
  4. **Silent cache drop on save:** When saving the workbook, `calc-host/src/save.rs:209` maps `CoreRef::Text(text) => CellText::new(text.clone()).map(CachedValue::Text)`. `CellText::new` returns `None` for any string exceeding 32,767 UTF-16 units, silently stripping the cell's cached `<v>` value on save while `EngineState` continues serving the oversized string in memory.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/catalogue/text_format.rs:1111-1118` (`regexreplace`)
  - `DnaCalc/crates/calc-engine/src/result.rs:169-176` (`NotModeled::publishable`)
  - `DnaCalc/crates/calc-host/src/save.rs:200-214` (`cached`)
- **Minimal Fix:**
  Enforce a bounded output ceiling inside `REGEXREPLACE` (Pass 2 CalcFunc Finding #2), AND bound `CoreRef::Text(t)` in `calc-engine/src/result.rs:172` (either enforcing `EXCEL_TEXT_MAX_UTF16_CODE_UNITS` or a documented publication refusal) so oversized strings cannot accumulate across cells or silently desync saved caches.

---

### 6. **[MEDIUM] C-Library FFI Entry Boundary (`calc-ffi-functions`) Invokes x87 Inline Assembly Without Masking or Clearing Host x87 `FPSW` Exceptions** (`DnaCalc/crates/calc-ffi-functions/src/lib.rs:294-317`; `DnaCalc/crates/calc-func/src/ported/excel_numeric/x87.rs:37-52, 250-263`)

- **Failure Mechanism:**
  Violates Pass 2 CalcFunc Assumption #3.
  1. `calc-ffi-functions::on` (`crates/calc-ffi-functions/src/lib.rs:294-317`), the common entry wrapper for DNA Calc's native C libraries (`dnacalc_functions`, `dnacalc_formulas`, `dnacalc_workbooks`), guards against panics (`catch_unwind`) and thread misuse, but performs **no x87 FPU control/status word protection**.
  2. As shown in Pass 2 CalcFunc Finding #8, `calc-func/src/ported/excel_numeric/x87.rs` executes x87 operations that latch sticky `FPSW` bits (`#P`, `#I`, `#Z`, `#O`, `#U`) and restore the caller's x87 control word via waiting `fldcw` without clearing newly raised `FPSW` flags, and `raw::ext_from_f64` executes `fld qword` without masking `#D`/`#I`.
  3. Any external native host (e.g., Delphi with default unmasked x87 `#I`/`#Z`/`#O`, or C/C++ with `_controlfp`) calling `dna_call` / `dna_evaluate` can trap with hardware `#MF` (`STATUS_FLOAT_*` / `SIGFPE`) on subnormal loads or on the first waiting x87 instruction executed after returning.
- **Code Reference:**
  - `DnaCalc/crates/calc-ffi-functions/src/lib.rs:294-317` (`on`)
  - `DnaCalc/crates/calc-func/src/ported/excel_numeric/x87.rs:37-52, 250-263`
- **Minimal Fix:**
  On `x86`/`x86_64`, save the caller's x87 CW/SW at the `calc-ffi-functions::on` entry boundary (masking all 6 x87 exceptions via `CW | 0x003F`) and execute `fnclex` before restoring the caller's CW on exit (in addition to clearing newly raised flags inside `x87.rs`).

---

### 7. **[MEDIUM] Unvalidated Public `WorkbookOp::SetTextSources` / `CellEdit::TextSources` Triggers Panic in `calc-doc::save::sheet`** (`DnaCalc/crates/calc-doc-model/src/root.rs:992-997`; `DnaCalc/crates/calc-host/src/command.rs:251`; `DnaCalc/crates/calc-doc/src/save/sheet.rs:1050-1053`)

- **Failure Mechanism:**
  Confirmed Pass 2 CalcDoc Assumption #3 (`PARTIAL` — internal callers safe, public API unguarded).
  1. `WorkbookOp::SetTextSources(BTreeMap<CellKey, Arc<[u8]>>)` (`calc-doc-model/src/op.rs:35`) and `CellEdit::TextSources(...)` (`calc-host/src/command.rs:251`) are public APIs. While `calc-doc-model/src/wire/mod.rs:444` explicitly refuses `SetTextSources` over JSON wire messages, and internal `calc-host` callers (`sheet_copy.rs:296`, `copy_metadata.rs:1055`) only forward entries parsed by `calc-doc::load`, `ModelRoot::apply` (`root.rs:992-997`) accepts arbitrary raw byte slices without verifying they form a valid `<c>` XML element.
  2. During save, `calc-doc/src/save/sheet.rs:1050-1053` executes:
     ```rust
     let (root, (_, end)) = Reader::new(&xml)
         .root("c")
         .expect("validated retained text cell");
     ```
     Any library/host caller supplying non-`<c>` or malformed XML bytes via `SetTextSources` / `CellEdit::TextSources` deterministically panics during `prepare_save`.
  *(Note: The other two Pass 2 `.expect()` flags in `save/sheet.rs` — `self.job.forms` at `:1103` and `self.job.dynamic_cm` at `:1125` — were verified strictly upheld by `save/author.rs:847-881`.)*
- **Code Reference:**
  - `DnaCalc/crates/calc-doc-model/src/root.rs:992-997` (`ModelRoot::apply`)
  - `DnaCalc/crates/calc-host/src/command.rs:251` (`CellEdit::TextSources`)
  - `DnaCalc/crates/calc-doc/src/save/sheet.rs:1037-1066` (`write_cell`)
- **Minimal Fix:**
  Validate retained `<c>` XML in `save/sheet.rs:1050-1053` (falling back to normal cell serialization or returning `SaveRefusal::InvalidPart` on error instead of `.expect(...)`), and optionally validate `<c>` root structure in `ModelRoot::apply` for `WorkbookOp::SetTextSources`.

---

### 8. **[MEDIUM] Non-Atomic Direct Disk Writes in `dna-onecalc-desktop` and Orphaned Temp File on Write Error in `dna-calc-desktop`** (`DnaCalc/apps/dna-onecalc-desktop/src/app.rs:307, 358, 394, 432`; `DnaCalc/apps/dna-calc-desktop/src/app/files.rs:216-225`)

- **Failure Mechanism:**
  Nuances Pass 2 CalcDoc Assumption #6 (`PARTIAL`).
  1. All production callers of `calc_doc::write` buffer the archive into an in-memory `Vec<u8>` first (`calc-host/src/automation/saving.rs:191-222`, `calc-formula-host/src/workbench_file.rs:224`), so mid-write `calc_doc::WriteError` never writes partial bytes to disk.
  2. However, `apps/dna-onecalc-desktop/src/app.rs:307, 358, 394, 432` writes those bytes directly over the target file with `std::fs::write(&path, bytes)` without a sibling temp file + rename. A disk-full error, I/O error, or process crash mid-write truncates and corrupts the user's existing workbook.
  3. In `apps/dna-calc-desktop/src/app/files.rs:216-225` (`write_replacing`), if `std::fs::write(&temporary, bytes)` fails partway through (`:220`), the function returns `Err` without removing `&temporary` (leaving a partial `.dnacalc-saving` file behind; compare `apps/dnacalc/src/tui.rs:93-101`, which cleans up `&temporary` on both write and rename failures).
- **Code Reference:**
  - `DnaCalc/apps/dna-onecalc-desktop/src/app.rs:307, 358, 394, 432`
  - `DnaCalc/apps/dna-calc-desktop/src/app/files.rs:216-225` (`write_replacing`)
  - Contrast: `DnaCalc/apps/dnacalc/src/tui.rs:90-101`
- **Minimal Fix:**
  Remove `&temporary` on `std::fs::write` error in `write_replacing` (`files.rs:220`) and use atomic temp-file + rename in `dna-onecalc-desktop/src/app.rs` as well.

---

### 9. **[LOW] `c_api_macros::marked` Bit-Packs Workbook Mark Into Upper 20 Bits of `SheetId::generation()`, Colliding After 4,096 Sheet Generations** (`DnaCalc/crates/calc-host/src/c_api_macros.rs:125, 164-170, 200-202`)

- **Failure Mechanism:**
  Nuances Pass 2 CalcFunc Assumption #7 (`PARTIAL`).
  1. `calc-doc-model/src/root.rs:762-769` validates `SheetId` via linear equality lookup (`self.sheets.iter().position(|entry| entry.id == sheet)`), so external `SheetId::from_parts` wire values (`calc-session-types/src/grid.rs:19, 33`) cannot cause out-of-bounds indexing.
  2. However, `calc-host/src/c_api_macros.rs:125, 164-170, 200-202` packs an external workbook index into `SheetId::generation() >> BOOK_BIT` (`BOOK_BIT = 12`) via `SheetId::from_parts(sheet.slot(), sheet.generation() | mark << BOOK_BIT)` and unpacks `own` via `sheet.generation() & ((1 << 12) - 1)`. If a workbook's `IdAllocator<SheetId>` recycles a slot 4,096 times (`generation >= 4096`), `home_of` (`c_api_macros.rs:164`) misclassifies the workbook's own sheet as belonging to workbook `mark = generation >> 12`, breaking or misrouting XLL C-API `xlc*` commands.
- **Code Reference:**
  - `DnaCalc/crates/calc-host/src/c_api_macros.rs:125, 146, 163-170, 184-191, 200-202` (`BOOK_BIT`, `home_of`, `addressed`, `marked`)
- **Minimal Fix:**
  Map `(workbook_mark, SheetId)` through a per-session handle table for XLL sheet IDs (or explicitly reject `sheet.generation() >= (1 << BOOK_BIT)` before bit-packing).

---

## Re-Verified Concurrency, Lock Ordering & Pass 2 Cross-Boundary Findings

1. **Lock Ordering & Poisoning (`calc-engine`):**
   - Verified the full synchronization graph across `Lines::lines` (`lines.rs:49`), `Lines::sums` (`lines.rs:51`), `Line` (`read.rs:2736`), `SpanMemo` (`span_memo.rs:114`), `Progress::observations` (`read.rs:1180`), and `AffectedSets::held` (`data_table.rs:166`): **strictly acyclic — no deadlock cycle exists.** `WorkbookReader::search_line` (`read.rs:2735-2746`) releases `Lines::lines` before acquiring `line.lock()`, and `read_on` only reads immutable snapshot/staged structures without acquiring any other lock.
   - Confirmed Pass 2 Fml/Engine Low Finding #1: `Lines`, `Line`, `SpanMemo`, and `Progress::observations` use `.expect()`/`.unwrap()`, causing poison cascades if a parallel worker panics and an embedding host catches the unwind, and `Lines::admit` (`lines.rs:93`) leaks counter increments on rejection.
2. **Detached Recalc Work & Cancellation (`calc-engine/src/detached_work.rs`, `calc-host/src/name_calculation.rs`):**
   - Verified single-threaded ownership, clean `Drop` cancellation + lane counter release (`name_calculation.rs:17-35`), and thorough 8-way staleness validation before resuming `EvalContinuation` (`detached_work.rs:263-290`, `name_calculation.rs:90-95`). No cancellation/drain race found.
3. **Full-Sheet Range Mutations (`calc-host`):**
   - Verified OOM-safe across `A:XFD`:
     - `FormatCells` (`format.rs:1530-1690`, `1376-1404`) uses sparse `StyleRuns::regions` and sparse `model.cells(area)` / `cell_formats()`.
     - `ClearContents` (`automation/mutation.rs:860`, `history.rs:572-576`, `calc-engine/src/edit.rs:378-393`) operates sparsely over `inputs.cells(*area)` and `state.anchors_in(*area)`.
     - `EnterSelection` (`session.rs:3334-3342`) enforces `count <= crate::copy::COPY_LIMIT`, and `Range.Value` (`automation/mutation.rs:869-879`) enforces `sum <= 1_048_576`.
4. **Re-Verified Pass 2 Cross-Boundary HIGH Findings:**
   - **P2-03 #3 (`CALL_DEPTH_LIMIT` & Worker Stacks):** Confirmed `parallel::evaluate_level` (`recalc.rs:3348-3364`) spawns default-stack (1–2 MB) workers with default `CALL_DEPTH_LIMIT = 64` while the 256 MB owner thread runs with `32_768` — additionally noting that `Binding::DataTable` (`recalc.rs:8897-8940`) also runs on those default-stack workers, compounding P2-03 Finding #4 (`WhatIf::outcome` unbounded native recursion).
   - **P2-03 #6 (`has_user_calls()` & `D*` Criteria):** Confirmed `recalc.rs:3313-3318` and `:8507-8518` miss dynamic `D*` criterion UDF/RTD compilation (`calc-fml/src/eval/run.rs:5144`). Verified that direct defined names (`Instruction::Name`) ARE inlined into `plan.blocks` (`compile.rs:1761, 1928, 2271`), so defined-name UDFs ARE caught by `has_user_calls()`, and `INDIRECT` (`run.rs:4981-5012`) only binds references, not UDFs.

---

## Pass 2 Cross-Crate Assumption Verification Table

| Source Report | # | Assumption Summary | Status | Exact Verification Evidence |
|---|---:|---|---|---|
| **P2-CalcFunc** | 1 | `NumericMode` (`ANSWERING` TLS) propagated across parallel recalc workers & no unguarded numeric helper calls outside `invoke`/`invoke_slice` | **VERIFIED** | `calc-engine/src/recalc.rs:8887,9160`, `data_table.rs:500`, `detached_work.rs:355` pass `NumericMode` on every worker/route; `calc-func/src/ported/excel_numeric/mod.rs:311-325` reads `ANSWERING` only in the 4 vendor-differing ops (`f2xm1`/`fyl2x`/`fpatan`/`tan`), all reached exclusively via `invoke`/`invoke_slice` (`call.rs:944,1044`). |
| **P2-CalcFunc** | 2 | Thread-local `USAGE` (`Running`) safe under `LAMBDA` re-entrancy & panic unwinding | **VERIFIED** | `calc-func/src/declared.rs:15-56`: `RUNNING` is a `Cell<Option<FunctionId>>` (not `RefCell`, no `BorrowMutError`), debug-only, and `Running::drop` (`:39-43`) restores `self.before` on normal return and panic unwind. |
| **P2-CalcFunc** | 3 | External FFI/COM/XLL/C-library entry boundaries preserve masked x87 FPU ABI | **VIOLATED** | `calc-ffi-functions/src/lib.rs:294-317` (`on`) enters `calc-func` with no x87 CW/SW save, mask, or `fnclex`, exposing hosts with unmasked x87 exceptions to `#MF`/`SIGFPE` (**Finding #6**). |
| **P2-CalcFunc** | 4 | Downstream crates safely handle `GEOMEAN` `+Inf`, `excel_overflow_number` `NaN`, `Unread`, and `GroupCellReference` | **VIOLATED** | `calc-engine/src/result.rs:171` refuses `GEOMEAN` `+Inf` as `NotModeled` while compound expressions leak unqualified `+Inf` (**Finding #4**); `calc-engine/src/recalc.rs:7011-7016,7078` swallows `excel_overflow_number` `NaN` via `f64::max` causing premature iteration convergence (**Finding #3**). (`evaluate_slice` at `run.rs:843-853` resolves `Unread`, `calc-host/src/save.rs:205` maps overflow to `#NUM!`, and `calc-func/src/format/mod.rs:382-410` formats both safely.) |
| **P2-CalcFunc** | 5 | Oversized `REGEXREPLACE` `ExcelText` (> 32,767 UTF-16 units) capped/refused at `calc-engine`/`calc-doc` boundaries | **VIOLATED** | `calc-engine/src/result.rs:172` accepts any `CoreRef::Text(_)` into published cells (enabling cross-cell exponential OOM), while `calc-host/src/save.rs:209` (`CellText::new`) silently drops the cached value on save (**Finding #5**). |
| **P2-CalcFunc** | 6 | `FloatStatus` (`!Sync` `Cell<bool>`) isolated per formula/criterion and `FunctionCallScratch::abandon()` lifecycle sound | **VERIFIED** | `calc-fml/src/eval/run.rs:499,732,3803` allocates/resets `FloatStatus` per `EvalContinuation` and per `D*` criterion; `scratch.abandon()` (`run.rs:2284,2321`) only runs after `invoke_slice` called `end()` or when an `EvalFault` aborts the entire formula; `float_status::begin` (`float_status.rs:244`) resets `unconverted`. |
| **P2-CalcFunc** | 7 | `IdAllocator` workbook-scoping & `from_parts` never allow cross-workbook collision or OOB slot indexing | **PARTIAL** | `calc-doc-model/src/root.rs:762-769` validates `SheetId` via linear equality search (wire `from_parts` in `calc-session-types/src/grid.rs:19,33` cannot OOB-index); however `calc-host/src/c_api_macros.rs:125,164-170,200-202` bit-packs workbook marks into `SheetId::generation() >> 12`, colliding after 4,096 generations (**Finding #9**). |
| **P2-CalcDoc** | 1 | `calc-doc` → `calcvba-ovba::cfb` (`Compound::open`/`read` panic-free, rejects FAT loops, no stream amplification; `cfb_write::write` sound) | **VERIFIED** | `CalcVBA/crates/calcvba-ovba/src/cfb.rs:100-170,235-264,295-365` validates headers, rejects DIFAT/FAT/MiniFAT loops and deep storages (`MAX_DEPTH = 64`), and bounds every `read()` stream by `<= data.len() + sector_size` before `encryption.rs:219`. `cfb_write.rs:240-468` is panic-free (minor note: v3 writer doesn't guard `entry.size > u32::MAX` if `max_package_bytes` were raised past 4 GiB). |
| **P2-CalcDoc** | 2 | `calc-doc` → `calc-fml` (`parse_formula`, `template_key`, `ReferenceRewriter` panic-free & valid output) | **PARTIAL** | `calc-engine/src/structural.rs:93-153` (`ReferenceRewriter`) is panic-free and validates rewritten length via `FormulaText::rewritten`; however `calc-fml`'s `parse_formula` / `legacy.rs` retains P2-03 Findings #5 (`InvokeExpr` nesting bypass) and #8 (`spelled_reference_is_range` recursion). |
| **P2-CalcDoc** | 3 | `calc-doc` → `calc-doc-model` (`save/sheet.rs:1103` `forms`, `:1125` `dynamic_cm`, `:1052` `SetTextSources`) | **PARTIAL** | `forms` and `dynamic_cm` verified strictly guaranteed by `save/author.rs:847-881`; `WorkbookOp::SetTextSources` / `CellEdit::TextSources` is unvalidated in `ModelRoot::apply` (`root.rs:992-997`) and panics `save/sheet.rs:1052` for non-`<c>` bytes (blocked over wire at `wire/mod.rs:444`, safe for internal `calc-host` callers; **Finding #7**). |
| **P2-CalcDoc** | 4 | `calc-host` / `calc-object-model` → `calc-xml::XmlTree` safe DOM mutations & lookups | **VIOLATED** | `calc-host/src/automation/custom_xml.rs:468,495,515,525,552-580,599,688-690,721` triggers OOB panic on stale `CustomXMLNode`, stack overflow on VBA depth loop, and duplicate-`xmlns` corruption (**Finding #2**). |
| **P2-CalcDoc** | 5 | `calc-host` / `calc-vba` → `calc-doc::vba` enforces internal OVBA CFB/decompression/module limits | **VERIFIED** | `CalcVBA/crates/calcvba-ovba/src/project.rs:43,158,186,234-254`, `compress.rs:29,55,71,95`, and `directory.rs:232,376` strictly bound `max_dir_bytes`, `max_modules`, `max_module_bytes`, and atomic `max_total_bytes`. |
| **P2-CalcDoc** | 6 | `PackageRead` / `PackageWrite` hosts handle mid-write errors atomically with temp-file rollback | **PARTIAL** | All production hosts buffer `calc_doc::write` into `Vec<u8>` first (`saving.rs:191-222`, `workbench_file.rs:224`), preventing partial writes from `save::write`; however `dna-onecalc-desktop/src/app.rs:307,358,394,432` writes directly via `std::fs::write`, and `dna-calc-desktop/src/app/files.rs:220` leaves `.dnacalc-saving` on write error (**Finding #8**). |
| **P2-CalcDoc** | 7 | Workspace builds do not unify `serde_json/arbitrary_precision` | **VERIFIED** | Verified absent in `DnaCalc/Cargo.lock` (downstream external unification risk remains per P2-02 Finding #13). |
| **P2-CalcDoc** | 8 | `xtask` / harness → `calc-verdict` honesty & `WitnessSet` safety | **PARTIAL** | `verdict.rs` enforces provenance/denominator/inventory invariants strictly; `WitnessSet::decode` retains P2-02 Finding #9 (nested `"array:..."` recursion & lenient `result_index`). |
| **P2-FmlEngine** | 1 | `calc-doc` / `calc-doc-model` → `calc-engine` (`DataTable` & `ArrayFormula` bounded) | **VIOLATED** | Confirmed: `calc-doc/src/load/sheet.rs:778,808,857` and `calc-doc-model/src/definitions.rs:36,398-400` impose no cell-count cap, triggering 17B-cell OOM in `EngineState::new` / `prepare_edit` (P2-03 Critical Finding #2). |
| **P2-FmlEngine** | 2 | `calc-doc::read_session` guarantees `row >= 1 && col >= 1` for `calc-formula-host/src/file.rs:165` | **VERIFIED** | `calc-doc/src/session.rs:306-307` derives `(row, column)` directly from `CellKey` (`1..=MAX_ROWS`, `1..=MAX_COLUMNS`). |
| **P2-FmlEngine** | 3 | `calc-fml::reference::read_cells(_with)` validates run bounds before unchecked indexing in `eval/cells.rs` | **VERIFIED** | `calc-fml/src/reference/read.rs:273-304` enforces `len <= total - covered` and checks `CellKey::new` before invoking `visit`, making `cells.rs:229,240,306,319,405-406` strictly in-bounds. |
| **P2-FmlEngine** | 4 | `Observed::read_area_by` `RefCell` non-reentrancy across `ReferenceReader::read_area` sinks & `LAMBDA` | **VERIFIED** | Rust's `&mut dyn CellReader` prevents `calc-func` `read_area` sinks from borrowing `EvalServices`/`CallableInvoker`; all production `ReadObserver` impls (`Unobserved`, `Reads`, `Instrument`) are pure recorders; `WhatIf::evaluate` uses `WhatIfReader` and `take()`s `self.observe` (`data_table.rs:487-491`). |
| **P2-FmlEngine** | 5 | `use_deep_stack_evaluation()` applies across full parallel recalculation | **VIOLATED** | `calc-engine/src/recalc.rs:3348-3364` spawns default-stack workers with `CALL_DEPTH_LIMIT = 64` instead of `32_768` (P2-03 High Finding #3), and also runs recursive `Binding::DataTable` on default-stack workers. |
| **P2-FmlEngine** | 6 | `calc-func` higher-order kernels (`MAKEARRAY`/`MAP`/`REDUCE`/`SCAN`/`BYROW`/`BYCOL`/`GROUPBY`/`PIVOTBY`) bound allocations & recurse via `prepare_closure` | **VIOLATED** | `MAKEARRAY` and `prepare_closure` are properly guarded, but `MAP`/`REDUCE`/`SCAN` `source_items`, `MAP` cross-product `shape`, and `PIVOTBY` output grid lack caps — causing 550 GB / 80 GB OOM & `wasm32` panics (**Finding #1**). |
| **P2-FmlEngine** | 7 | Host `ExternalReturns` & `RtdConnector` cannot re-entrantly borrow `calc-formula-host::Session` during message pumping | **VERIFIED** | `apps/dna-onecalc-desktop/src/app.rs:512,532` calls `pump_pending()` during `idle`/`await_return`, and `:724-801` safely serializes re-entrant UI requests via `self.busy` + `self.waiting` queue and guards `close_requested`/`poll_rtd` with `self.backend.try_borrow_mut()`. |
| **P2-FmlEngine** | 8 | Host callers uphold `EngineState` single-writer, `ModelRoot` lineage consistency, and OOM-safe full-sheet mutations | **PARTIAL** | `publish_ready` (`recalc.rs:3394`) omits `inputs.edition() != work.edition` (P2-03 Finding #9); `NameCalculationWork` (`detached_work.rs:263-290`) and `calc-host` full-sheet mutations (`FormatCells`/`ClearContents`/`EnterSelection`) verified sound and OOM-safe. |
| **P2-FmlEngine** | 9 | `CompiledPlan::has_user_calls()` covers all dynamic callable routes on parallel workers | **VIOLATED** | `recalc.rs:3313-3318,8507-8518` miss dynamic `D*` database criterion UDF/RTD calls (`run.rs:5144`, P2-03 High Finding #6). Verified `Instruction::Name` inlines into `plan.blocks` (caught) and `INDIRECT` only resolves references. |
