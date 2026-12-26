# Pass 1 Cartography: Core Calculation & Document Stack (`DnaCalc`)

**Scope:** 12 workspace crates under `DnaCalc` totaling **573 `.rs` files** and **373,933 LOC** (all 12 declared `portability = "portable"`).  
**Layering authority:** `DnaCalc/tools/xtask/architecture.json` (mechanically enforced via `cargo xtask sweep`).

---

## 1. Crate Inventory, Portability & Dependency DAG

| Crate | `.rs` Files | LOC | Portability | `CONTRACT.md` | Direct Workspace Deps | Direct External Deps (prod) |
|---|---:|---:|:---:|:---:|---|---|
| `crates/calc-value` | 8 | 3,732 | `portable` | Yes | *(none)* | *(none; `Arc`-only invariant)* |
| `crates/calc-syntax` | 2 | 110 | `portable` | No | *(none)* | `serde =1.0.229` |
| `crates/calc-xml` | 4 | 1,731 | `portable` | No | *(none)* | `quick-xml =0.37.5` |
| `crates/calc-catalogue` | 27 | 16,786 | `portable` | Yes | `calc-value` | *(none)* |
| `crates/calc-func` | 205 | 139,757 | `portable` | Yes | `calc-value`, `calc-catalogue` | `libm 0.2`, `sxd-document 0.3.2`, `sxd-xpath 0.4.2` |
| `crates/calc-doc-model` | 32 | 15,270 | `portable` | Yes | `calc-value`, `calc-syntax` | `serde =1.0.229`, `serde_json =1.0.154` |
| `crates/calc-fml` | 35 | 34,138 | `portable` | Yes | `calc-catalogue`, `calc-syntax`, `calc-func`, `calc-macro-security` | `serde =1.0.229` (`derive`) |
| `crates/calc-formula-kernel` | 6 | 2,309 | `portable` | No | `calc-fml`, `calc-func`, `calc-skin` | *(none)* |
| `crates/calc-doc` | 170 | 96,629 | `portable` | Yes | `calc-catalogue`, `calc-doc-model`, `calc-xml`, `calc-fml` | `aes =0.8.4`, `sha2 =0.10.9`, `quick-xml =0.37.5`, `miniz_oxide =0.8.9`, `encoding_rs =0.8.44`, `calcvba-ovba` (git rev `94111d37`) |
| `crates/calc-formula-host` | 19 | 9,559 | `portable` | No | `calc-doc`, `calc-fml`, `calc-formula-kernel`, `calc-skin`, `calc-func`, `calc-macro-security`, `calc-vba` | `serde =1.0.229` (`derive`) |
| `crates/calc-engine` | 40 | 37,492 | `portable` | Yes | `calc-catalogue`, `calc-value`, `calc-doc-model`, `calc-fml` | *(none)* |
| `tools/calc-verdict` | 25 | 16,420 | `portable` | No | `calc-catalogue`, `calc-value` | `serde =1.0.229`, `serde_json =1.0.154` |

### Dependency DAG & Key Layering Invariants (`tools/xtask/architecture.json`)
```text
calc-value ──┬──> calc-catalogue ──┬──> calc-func ──────────┬──> calc-fml ──┬──> calc-engine
             │                     │                        │               ├──> calc-doc (lexer/shift only)
             ├──> calc-doc-model ──┼────────────────────────┼───────────────┼──> calc-engine & calc-doc
             │                     └──> tools/calc-verdict  │               └──> calc-formula-kernel ──> calc-formula-host
calc-syntax ─┴──> calc-doc-model, calc-fml                  └──> calc-formula-kernel, calc-formula-host
calc-xml ───────> calc-doc (+ calc-com-host outside scope)
```
- **Strict isolation walls enforced by `architecture.json`:**
  - `calc-engine` **never** depends on `calc-doc` (only `calc-doc-model`), `calc-host`, or apps (`architecture.json:418-426`).
  - `calc-doc` **never** depends on `calc-engine`, `calc-host`, or `calc-vba` (`architecture.json:475-483`), though it depends on external `calcvba-ovba` for OLE CFB (`xls/cfb.rs`, `xls/cfb_write.rs`) and deterministic source-only VBA authoring (`vba_write.rs`).
  - `calc-formula-host` (skin 0 / Formula Explorer) **never** reaches `calc-engine`, `calc-host`, or `calc-skin-host` (`architecture.json:50-59`), but *does* pull in `calc-doc` and `calc-vba`.
  - `calc-verdict` **never** depends on `calc-func`, `calc-fml`, `calc-engine`, `calc-doc-model`, `calc-doc`, or `calc-host` (`architecture.json:485-497`) so the code under test is never part of its own judge.
  - All 12 crates are `portable`: no `std::fs`, `std::process`, `std::os`, `std::net`, or OS-binding crates; I/O is strictly trait-injected (`PackageRead` / `PackageWrite` in `calc-doc`, `ReferenceReader` / `HostFacts` in `calc-fml`/`calc-func`).

---

## 2. Public API & Untrusted Input Entrypoints

| Crate | Primary Entrypoints (`DnaCalc/<path>:<line>`) | Untrusted Input Surface |
|---|---|---|
| `calc-doc` | `open` (`crates/calc-doc/src/lib.rs:231`), `open_with_password` (`lib.rs:245`), `archive_files` (`lib.rs:214`), `convert_binary_workbook` (`lib.rs:377`), `legacy_workbook_report` (`lib.rs:365`), `OfficeUi::parse` (`office_ui.rs:423`) | Arbitrary `.xlsx`/`.xlsm`/`.xlsb`/`.xls`/`.xla`/`.xlt` bytes: custom ZIP/ZIP64 + DEFLATE (`zip/mod.rs:136`), OLE CFB + MS-OFFCRYPTO AES Agile/Standard (`encryption.rs:174`), BIFF2–8 + XOR/RC4/CryptoAPI (`xls/mod.rs:115`, `xls/crypto.rs`), MS-XLSB binary records + RPN formulas (`xlsb/mod.rs:350`, `xlsb/records.rs:24`, `xlsb/formula.rs`), SpreadsheetML XML + Strict-to-Transitional conversion, opaque `vbaProject.bin` extraction (`vba.rs:97`), RibbonX (`office_ui.rs`). |
| `calc-xml` | `XmlPart::reader` (`crates/calc-xml/src/xml.rs`), `XmlTree::parse`/`load`/`fragment` (`crates/calc-xml/src/tree.rs:101-123`), `RibbonDocument::parse` (`crates/calc-xml/src/ribbon.rs`) | Arbitrary XML byte streams (OOXML parts, custom XML, RibbonX). Rejects `<!DOCTYPE`, custom entities, unbound prefixes; enforces `XmlLimits` (`max_depth: 256`, `max_attributes: 128`). |
| `calc-doc-model` | `ModelRoot::apply` (`crates/calc-doc-model/src/root.rs:716`), `decode_batch` (`wire/mod.rs:469`), `wire::json::parse` (`wire/json.rs:93`) | Versioned JSON `OpBatch` payloads from UI/host/wire; custom `serde` `NodeVisitor` to reject duplicate keys. |
| `calc-fml` | `parse_formula` (`crates/calc-fml/src/syntax/parser.rs:34`), `compile`/`compile_loaded` (`eval/compile.rs:156`), `evaluate` / `EvalContinuation` (`eval/run.rs:325`), `bind_references` (`reference/bind.rs`) | Arbitrary formula strings (up to `FORMULA_MAX_UTF16_CODE_UNITS`, nested functions, `LAMBDA`/`LET` recursion, R1C1/A1/structured refs, number formats). |
| `calc-func` | `invoke` (`crates/calc-func/src/call.rs:615`), `FILTERXML` (`catalogue/text_format.rs:1366-1455`), `REGEXTEST`/`REGEXEXTRACT`/`REGEXREPLACE` (`ported/regex/`), `text_file_rows` (`lib.rs:109`) | Untrusted cell strings passed to **third-party `sxd-document`/`sxd-xpath`** (`FILTERXML`), custom PCRE2-like regex parser/VM (`ported/regex/`), number/date text parsers, and x87 inline assembly kernels. |
| `calc-engine` | `prepare_edit` / `commit_edit` (`crates/calc-engine/src/edit.rs:221,871`), `begin_recalc` / `step` / `finish` (`recalc.rs:1125,1939,2863`), `publish_ready` (`recalc.rs:3374`) | Complex dependency graphs, dynamic spills, circular iterative references, data tables, external/async returns, multi-threaded level recalculation. |
| `calc-formula-host` | `file::open` (`crates/calc-formula-host/src/file.rs:94`), `file::read_vba_addin` (`file.rs:209`), `file::read_item` (`file.rs:381`), `open_workbench` (`workbench_file.rs:47`), `FormulaHost` (`trial.rs`) | Explorer `.xlsx`/`.xlsm` session files, JSON `Trial`/`Shown`/`Authored`/`cf` serde payloads, VBA add-in blobs. |
| `calc-verdict` | `CaptureRecord::decode`, `ResultSet::decode`, `EvaluationRecord::decode`, `judge` (`tools/calc-verdict/src/verdict.rs`), `WitnessSet` (`witness.rs:629-636`) | Untrusted/archived JSON capture & witness files (custom duplicate-key-preserving `serde` visitor in `json.rs:108`). |

---

## 3. High-Risk Zones & Exact Locations

### 3.1 ALL `unsafe` Blocks (Complete Exhaustive Inventory)
Across all 12 crates (373,933 LOC), **`unsafe` appears in exactly ONE file**:
- **`DnaCalc/crates/calc-func/src/ported/excel_numeric/x87.rs`** — **19 `unsafe` inline `core::arch::asm!` blocks** (x86/x86_64 hardware x87 FPU backend):
  - Production double-rounded & ATAN kernels:
    - `atan`: `x87.rs:37` (`fnstcw`/`fldcw`/`fld`/`fld1`/`fpatan`/`fstp`/`fldcw`, `options(nostack, preserves_flags)`)
    - `atan_reduced`: `x87.rs:71` (`fpatan` + `fldpi`/`fdiv`/`fsubrp`, `options(nostack, preserves_flags)`)
    - `mul`, `add`, `sub`, `div`, `recip`: `x87.rs:94, 123, 149, 175, 201`
  - Raw 80-bit `Ext80` instruction wrappers (`mod raw`):
    - `ext_from_f64` (`x87.rs:254`), `ext_to_f64` (`x87.rs:272`), `ext_binop!` (`ext_add`/`sub`/`mul`/`div` at `x87.rs:296`), `ext_unop!` (`ext_abs`/`chs`/`sqrt`/`rndint`/`sin`/`cos`/`f2xm1` at `x87.rs:341`)
    - **`ext_tan` (`x87.rs:399`)**: runs `fptan` followed unconditionally by `fstp st(0)` and `fstp tbyte ptr [{out}]`. Per Intel SDM, if `|x| >= 2^63`, `fptan` sets `C2=1` and **does not push `1.0`**, causing the second `fstp` to pop an empty x87 stack (x87 stack underflow / `#IS` exception / NaN corruption). Callers must strictly enforce `|x| < 2^63`.
    - `ext_fyl2x` (`x87.rs:422`), `ext_fyl2xp1` (`x87.rs:447`, ISA domain `|x| < 1 - sqrt(2)/2`), `ext_fpatan` (`x87.rs:471`), `ext_scale` (`x87.rs:496`)
    - **`ext_prem!` (`ext_prem`/`ext_prem1` at `x87.rs:527`) & `ext_prem1_quo` (`x87.rs:574`)**: inline assembly backward branch loop (`2: fprem[1]; fnstsw ax; test ah, 4; jnz 2b`) iterating until C2 clears; relies on ISA guarantees that degenerate/zero/Inf/NaN operands clear C2.
    - `ext_const!` (`fldpi`/`fldl2e`/`fldl2t`/`fldln2`/`fldlg2`/`fld1` at `x87.rs:611`)
  - Test helper: `control_word` (`x87.rs:688`).
  - *Note:* `x87.rs` lines 94–622 omit `options(nostack)` and assume x87 stack is clean on entry/exit and masked exceptions in `CW_CORE = 0x133F` prevent SIGFPE; also note `fldcw` after `fnstcw` without `fnclex` could unmask an exception raised inside the block if caller's saved CW had unmasked FP exceptions!

### 3.2 Concurrency, Thread Spawning & Synchronization Primitives
1. **Parallel Recalculation (`std::thread::scope`) — Native-Only Path Inside Portable Crate:**
   - `DnaCalc/crates/calc-engine/src/recalc.rs:2966-3369` (`#[cfg(not(target_arch = "wasm32"))] mod parallel`):
     - `evaluate_level` (`recalc.rs:3290-3368`) spawns `locals.len() - 1` worker threads via `std::thread::scope` (`recalc.rs:3348`), distributing formula indices in chunks of `CHUNK = 32` via `AtomicUsize::fetch_add(..., Ordering::Relaxed)` (`recalc.rs:3299, 3305`) into `Vec<OnceLock<LevelAttempt>>` (`recalc.rs:3300`).
     - **TLS Discrepancy Hazard:** Worker threads start with fresh thread-locals, so an owner thread's `calc_fml::set_call_depth_limit(EXCEL_CALL_DEPTH)` (`crates/calc-fml/src/eval/run.rs:232-246`) or `calc_func::trace::with_trace` (`crates/calc-func/src/trace.rs:131-133`) is **not inherited** by scoped worker threads!
     - *(Note: the only other `std::thread::spawn` calls in scope are test-only at `crates/calc-fml/src/callable.rs:1324, 1332`.)*
2. **Locks (`Mutex` / `RwLock`) & Poisoning Surface (All in `calc-engine`):**
   - `DnaCalc/crates/calc-engine/src/lines.rs:49-51, 74`: `Lines` holds `Mutex<HashMap<Place, Option<Arc<Mutex<Line>>>>>` (nested mutex hierarchy!) and `Mutex<HashMap<GridArea, AreaSum>>`, plus `AtomicUsize` (`held`). Acquired with `.lock().expect("no sum panics")` / `.expect("no search panics")` (`lines.rs:59, 67, 78, 98, 103`) and inner `line.lock().expect("no search panics")` at `crates/calc-engine/src/read.rs:2736`. Inner lock is held across `self.read_on(...)` (`read.rs:2744`), which must be audited in Pass 2 for re-entrancy/lock-ordering deadlocks (e.g. if `read_on` touches `SpanMemo`, `ObservationSnapshots`, or `Lines`).
   - `DnaCalc/crates/calc-engine/src/span_memo.rs:114`: `SpanMemo(RwLock<Held>)` shared across parallel worker threads; all 6 sites use `.read().expect(...)` / `.write().expect(...)` / `.get_mut().expect(...)` (`span_memo.rs:122, 134, 147, 159, 177, 185`). Any worker panic while holding write lock poisons `SpanMemo` permanently for the run.
   - `DnaCalc/crates/calc-engine/src/read.rs:1180`: `observations: Mutex<ObservationSnapshots>`, accessed via `.get_mut().unwrap()` (`read.rs:1297, 1308`) and `.lock()` (`read.rs:3315`).
   - `DnaCalc/crates/calc-engine/src/data_table.rs:166`: `AffectedSets::held: Mutex<HeldSets>`, recovers from poison via `.unwrap_or_else(PoisonError::into_inner)` (`data_table.rs:223`).
   - `DnaCalc/crates/calc-engine/src/recalc.rs:3347, 3359`: `workers: Mutex<GrowthWork>` (feature `growth-counts` only), `.lock().unwrap()`.
3. **Interior Mutability (`RefCell` / `Cell` / `OnceCell` / `OnceLock` / `LazyLock` / `Atomic*`):**
   - **Heavy `RefCell`/`Cell` clusters (potential `BorrowMutError` panics on re-entrant callbacks/eval):**
     - `crates/calc-engine/src/recalc.rs` (38 sites, e.g. `observer: RefCell` at `recalc.rs:9081`, `OnceCell` at `recalc.rs:6636, 6690`, `OnceLock<Option<Levels>>` at `recalc.rs:4975`)
     - `crates/calc-engine/src/read.rs` (25 sites: `views: RefCell<Vec<Weak<CachedReadView>>>` at `read.rs:60`, `trace`/`missed`/`iterative` `RefCell`s at `read.rs:540, 545, 650, 1528`, `OnceCell` at `read.rs:1679`)
     - `crates/calc-fml/src/eval/run.rs` (15 sites: `RefCell` on evaluator state & reference source at `run.rs:102, 709`; `OnceLock<CalcValue>` memo at `run.rs:4272`)
     - `crates/calc-engine/src/data_table.rs` (12 sites: `memo`/`refused`/`observe` `RefCell`s at `data_table.rs:317-321, 369-376`)
     - `crates/calc-fml/src/reference/tracked.rs` (12 sites) and `crates/calc-engine/src/detached_work.rs` (10 sites, `detached_work.rs:312-330`)
     - `crates/calc-formula-host/src/rtd.rs:27` (`Rc<RefCell<Vec<...>>>`)
   - **Process-global `AtomicU64` counters** (all monotonic ID generators; check `u64` / `NonZeroU64` overflow/expect handling):
     - `crates/calc-doc-model/src/root.rs:18,20`, `name_table.rs:19,20,31`; `crates/calc-fml/src/callable.rs:192`, `reference/tracked.rs:31`; `crates/calc-func/src/udf.rs:265,329`; `crates/calc-engine/src/state.rs:444,445`, `recalc.rs:2765`, `linked.rs:103`, `read.rs:3304`, `contract.rs:894`; `crates/calc-formula-host/src/session.rs:273`.
   - **Global `OnceLock`/`LazyLock` caches:**
     - `crates/calc-value/src/value.rs:812`, `crates/calc-doc-model/src/input.rs:113`, `name_table.rs:83`, `preset_geometry.rs:18`, `crates/calc-fml/src/eval/builtins.rs:6`, `crates/calc-func/src/catalogue/comparison/sort_key.rs:137`, `ported/regex/unicode.rs:58,144,168`, `crates/calc-doc/src/{cell_styles.rs:22, pivot_style.rs:67, table_style.rs:53}`, `crates/calc-engine/src/state.rs:265`.
   - **Production `thread_local!` state:**
     - `crates/calc-fml/src/eval/run.rs:232` (`CALL_DEPTH_LIMIT`)
     - `crates/calc-func/src/ported/excel_numeric/mod.rs:262, 407` (`ANSWERING`, `FPU_COUNTS`/`FOUR_CALLS` under `x87-count`)
     - `crates/calc-func/src/trace.rs:131` (`ACTIVE`, `CURRENT`)
     - `crates/calc-func/src/declared.rs:16` (`RUNNING`, `#[cfg(debug_assertions)]`)
     - `crates/calc-engine/src/schedule_trace.rs:55` (`RECORDS`), `work_count.rs:33, 61`, `read.rs:30` (`OBSERVATION_SNAPSHOTS`)
     - *(Test-only TLS: `calc-engine/src/span_memo.rs:198`, `calc-doc/src/load/mod.rs:1990`, `calc-doc/src/save/reader.rs:93`, `calc-doc/src/xlsb/encode.rs:1586, 1602`.)*

### 3.3 Custom `Drop` Implementations (Complete Inventory)
1. `DnaCalc/crates/calc-fml/src/syntax/tree.rs:104` — `impl Drop for SyntaxNode`: iterative drain preventing stack overflow when dropping deeply nested formula syntax trees (paired with iterative `Clone` at `tree.rs:125` and `PartialEq` at `tree.rs:161`).
2. `DnaCalc/crates/calc-engine/src/edit.rs:234` — `impl Drop for PreparedEngineChange`: rolls back reserved `NodeId` allocations in `EngineState::node_ids()` if a staged edit is dropped without `commit_edit`.
3. `DnaCalc/crates/calc-func/src/ported/excel_numeric/mod.rs:290` — `impl Drop for AnsweringAs`: restores `ANSWERING` TLS (`!Send` via `PhantomData<*const ()>`).
4. `DnaCalc/crates/calc-func/src/declared.rs:39` — `impl Drop for Running`: restores `RUNNING` TLS (`debug_assertions` only).
5. `DnaCalc/crates/calc-func/src/trace.rs:189` — `impl Drop for TraceGuard`: restores `ACTIVE` TLS on unwind/return.
- *Notable absence:* `crates/calc-doc/src/encryption.rs:35` (`Encryption { password: String, secret: Vec<u8> }`) has **no zeroizing `Drop`** (though `Debug` redacts it at `encryption.rs:42`).

### 3.4 Serialization, Crypto, Binary, XML & ZIP Parsing Boundaries
1. **`FILTERXML` Unbounded Third-Party XML/XPath (`crates/calc-func/src/catalogue/text_format.rs:1381-1439`):**
   - Unlike `calc-xml`, `FILTERXML` feeds untrusted formula string arguments directly into `sxd_document::parser::parse(&xml)` (`text_format.rs:1382`) and `sxd_xpath::Factory::new().build(&path)` (`text_format.rs:1417`) with **no pre-parse DOCTYPE/entity block, no nesting depth cap, and no XPath evaluation step/memory cap**. High-priority DoS / stack-overflow / entity-expansion target!
2. **Custom ZIP/DEFLATE & OPC Container (`crates/calc-doc/src/zip/mod.rs`, `opc.rs`, `policy.rs`):**
   - Hand-rolled ZIP/ZIP64 central directory + local header parser (`zip/mod.rs:136`) with `miniz_oxide` output-limited inflate (`zip/mod.rs:29-30`), overlap checks, and `OpenPolicy` defaults (`policy.rs:34-47`: 1 GiB max package/part, 4 GiB total expanded, 20k entries, 200× ratio cap above 64 MiB). Still uses unchecked slice indexing in `le16`/`le32`/`le64` (`zip/mod.rs:103-113`), relying on caller length checks.
3. **OOXML & Legacy BIFF Cryptography (`crates/calc-doc/src/encryption.rs`, `password.rs`, `xls/crypto.rs`):**
   - `encryption.rs:25`: `MAX_SPIN = 10_000_000` allows up to 10M hash iterations on untrusted files (severe CPU DoS vector, especially on single-threaded `wasm32`).
   - `encryption.rs:244-250`: `verifier + 4..verifier + 20`, `verifier + 20..verifier + 36`, `verifier + 40..verifier + 72` perform unchecked addition on `verifier` (derived from untrusted `header_size`); near `usize::MAX` on 32-bit `wasm32` this can wrap/panic.
   - `encryption.rs:8-10`: Re-encryption derives fresh salts/keys deterministically via HMAC-SHA-512 of package hash keyed by opened file's secret key (no CSPRNG in portable crate).
   - `xls/crypto.rs:44-144`: Hand-rolled MD5 (recomputes 64 constants via `f64::sin()` + 3 heap `Vec` allocations per call!), SHA-1, RC4, XOR obfuscation.
4. **Binary Legacy `.xls` (OLE CFB + BIFF2–8) & `.xlsb` (MS-XLSB) Codecs (`crates/calc-doc/src/xls/`, `crates/calc-doc/src/xlsb/`):**
   - `xls/cfb.rs` delegates OLE CFB parsing to external `calcvba-ovba::cfb`; `xls/drawing.rs:216` calls `miniz_oxide::inflate::decompress_to_vec_zlib_with_limit`; `xls/codepage.rs` calls `encoding_rs` for CJK codepages; `xls/formula.rs` & `xlsb/formula.rs` decode binary RPN token streams into formula text.
   - `xlsb/records.rs:24-63`: Decodes all records of a binary part into a `Vec<Record>` upfront (~12× memory amplification on 2-byte zero-length records).
   - `vba.rs:97-117`: `vbaProject.bin` extraction is bounded by `VbaReadPolicy { max_project_bytes: 8 MiB }` and treats the blob as opaque (delegating OVBA parsing to `calc-vba`).
5. **Bounded XML Reader vs. Raw XML Splicing (`crates/calc-xml/`, `crates/calc-doc/src/save/`):**
   - `calc-xml/src/xml.rs`: Rejects `<!DOCTYPE`, undefined entities, unbound prefixes, non-UTF-8; enforces `max_depth = 256`, `max_attributes = 128`; zero `unwrap`/`expect`/`panic`.
   - `calc-xml/src/tree.rs:108-140`: `XmlTree::read` copies bytes and parses twice (first via `XmlReader`, then raw `quick_xml::Reader`); `load` orphans prior nodes in `self.nodes` arena without reclamation.
   - `crates/calc-doc/src/save/array_metadata.rs:73-77` (`set_count`): performs raw `text.find('>')` / `text.find(" count=\"")` string slicing with `.expect(...)` on round-tripped XML — fragile against single-quoted attributes or `>` inside attribute values.
6. **JSON Wire Codecs & `serde_json` Feature-Unification Hazard:**
   - `crates/calc-doc-model/src/wire/json.rs:13-20` and `tools/calc-verdict/src/json.rs:14-20`: custom `serde::Visitor` rejects duplicate JSON object keys, **explicitly relying on `serde_json` NOT enabling `arbitrary_precision`** anywhere in the Cargo feature-unification graph (otherwise floats arrive via `visit_map` as `Node::Object`).
   - `crates/calc-formula-host/src/{session.rs, shown.rs, cf.rs, specimen.rs}` and `crates/calc-fml/src/callable.rs` use `#[derive(Serialize, Deserialize)]` with `#[serde(default)]`.

### 3.5 Production Panic Surface & Recursion Limits
Exact non-test production counts (`todo!()` / `unimplemented!()` = **0** across all 12 crates):

| Crate | `unwrap` | `expect` | `panic!` | `unreachable!` | Top Production Hotspots (`file:line`) |
|---|---:|---:|---:|---:|---|
| `calc-doc` *(excl. `save/tests.rs`)* | ~43 | ~205 | 2 | 17 | `save/sheet.rs` (21, e.g. `:233`), `load/sheet.rs` (14, e.g. `:189`), `save/array_metadata.rs` (13, e.g. `:73`), `save/structural.rs` |
| `calc-func` | 19 | 198 | 20 | 30 | `decimal.rs` (20, `:94`), `catalogue/lookup.rs` (20, `:274`), `catalogue.rs` (18, `:289`), `ported/regex/parse.rs` (17, `:346`) |
| `calc-engine` | 29 | 161 | 2 | 9 | `recalc.rs` (81, `:670`), `state.rs` (16, `:289`), `random_workbook.rs` (16, `:51`), `pivot/axis.rs` (12, `:145`), `span_memo.rs` (8, `:122`) |
| `calc-fml` | 8 | 125 | 0 | 8 | `eval/run.rs` (69, `:598`), `callable.rs` (13, `:199`), `eval/compile.rs` (9, `:802`), `reference/transform.rs` (8, `:147`) |
| `calc-doc-model` | 10 | 33 | 1 | 19 | `wire/capability.rs` (19, `:404`), `cells.rs` (9, `:48`), `axis_layout.rs` (6, `:220`), `style.rs` (5, `:419`), `root.rs` (5, `:613`) |
| `tools/calc-verdict` | 2 | 41 | 0 | 2 | `generator/syntax.rs` (27, `:26`), `generator/mod.rs` (7, `:51`), `verdict.rs` (3, `:573`) |
| `calc-formula-host` | 1 | 29 | 1 | 0 | `trial.rs` (5, `:27`), `session.rs` (5, `:301`), `file.rs` (5, `:102`), `workbench_file.rs` (4, `:69`) |
| `calc-catalogue` | 7 | 3 | 5 | 0 | `lifting.rs` (6, `:416`), `lib.rs` (2, `:44` const panics), `unheld.rs` (`:84`), `ported.rs` (`:63`) |
| `calc-formula-kernel` | 0 | 5 | 0 | 0 | `result.rs` (5, `:173`) |
| `calc-value` | 0 | 1 | 0 | 0 | `value.rs:281` |
| `calc-xml` / `calc-syntax` | 0 | 0 | 0 | 0 | Clean (zero production panic macros/unwraps) |

**Verified Recursion & Resource Limits:**
- **Formula parser (`crates/calc-fml/src/syntax/parser.rs:31, 863`):** `MAX_FUNCTION_NESTING = 64` (non-recursive parser + iterative `Drop`/`Clone`/`PartialEq` in `syntax/tree.rs:104-165`).
- **Formula evaluator (`crates/calc-fml/src/eval/run.rs:224-260`):** `MAX_CALL_DEPTH = 64` default (TLS-configurable up to `EXCEL_CALL_DEPTH = 32_768` via `set_call_depth_limit`, which recurses on the native stack!), plus `RECURSION_BUDGET` (`16,383` units) for `LAMBDA` calls.
- **Regex engine (`crates/calc-func/src/ported/regex/`):** `parse.rs:1075, 1347` (`NEST_LIMIT`), `compile.rs:567` (`depth > 1000`), `vm.rs:146, 363` (`Limits` for heap/calls/depth — verify whether pattern directives `(*LIMIT_HEAP=...)` at `parse.rs:348-350` can raise limits above safe defaults!).
- **XML & ZIP (`calc-xml/src/xml.rs:29-30`, `calc-doc/src/policy.rs:36-45`, `vba.rs:34`):** `max_depth = 256`, `max_attributes = 128`, `max_package_bytes = 1 GiB`, `max_part_bytes = 1 GiB`, `max_expanded_bytes = 4 GiB`, `max_entries = 20_000`, `max_expansion_ratio = 200` (above 64 MiB), `max_project_bytes = 8 MiB`.

---

## 4. Ordered Audit Queue (Pass 2 & Pass 3)

Ordered by **blast radius × exploitability / memory-safety & state complexity**:

1. **Slice 1A-1 — `calc-func` Hardware `x87` Inline Assembly (`unsafe` Audit)**
   - **Target:** `crates/calc-func/src/ported/excel_numeric/{x87.rs, mod.rs, soft87.rs, nt_chains.rs}`
   - **Focus:** Only `unsafe` code in the 12-crate stack (19 `asm!` blocks). Verify x87 stack balance on edge/NaN/Inf/`|x|>=2^63` inputs (`ext_tan` `fptan` underflow, `ext_prem*` loop termination, `ext_f2xm1`/`ext_fyl2xp1` preconditions), `fnstcw`/`fldcw` exception-unmask hazard without `fnclex`, 32-bit vs 64-bit register constraints, and `soft-x87` / hardware parity.
2. **Slice 1A-2 — `calc-doc` Untrusted Archive, Crypto & Legacy Binary Parsers**
   - **Target:** `crates/calc-doc/src/{zip/mod.rs, opc.rs, policy.rs, encryption.rs, password.rs, xls/crypto.rs, xls/records.rs, xls/formula.rs, xlsb/records.rs, xlsb/formula.rs}`
   - **Focus:** Integer overflows (`encryption.rs:248-250` on wasm32), `MAX_SPIN = 10_000_000` CPU DoS, `le16`/`le32`/`le64` unchecked slicing in `zip/mod.rs`, `xlsb/records.rs` 12× record-vec amplification, ZIP/CFB/BIFF/XLSB malformed-input panics, and secret material lifetime.
3. **Slice 1A-3 — `calc-func` Untrusted Cell Input Parsers (`FILTERXML` & PCRE2 Regex VM)**
   - **Target:** `crates/calc-func/src/catalogue/text_format.rs` (`FILTERXML`: `sxd-document` + `sxd-xpath`), `crates/calc-func/src/ported/regex/{parse.rs, compile.rs, vm.rs, size.rs}`
   - **Focus:** XXE / billion-laughs / deep-nesting stack overflow / XPath DoS in `sxd-document`/`sxd-xpath`; regex `(*LIMIT_*)` directive clamping, backtracking / heap / recursion bounds, and 17 `expect()` calls in `regex/parse.rs`.
4. **Slice 1A-4 — `calc-engine` Parallel Recalculation, Lock Hierarchy & State Consistency**
   - **Target:** `crates/calc-engine/src/{recalc.rs (mod parallel & step/publish), lines.rs, span_memo.rs, read.rs, data_table.rs, state.rs, edit.rs}`
   - **Focus:** `std::thread::scope` TLS propagation mismatch (`CALL_DEPTH_LIMIT`), nested `Mutex` (`Lines` -> `Line`) + `RwLock` (`SpanMemo`) lock ordering and poisoning cascades (`.expect(...)` on locks), `RefCell` borrow-conflict risks during callbacks/observers, spill/cycle publication invariants, and `PreparedEngineChange` rollback soundness.
5. **Slice 1A-5 — `calc-fml` Evaluator Continuations, Stack Recursion & Reference Binding**
   - **Target:** `crates/calc-fml/src/eval/{run.rs, compile.rs, closure.rs, entry.rs}`, `crates/calc-fml/src/syntax/parser.rs`, `crates/calc-fml/src/callable.rs`
   - **Focus:** 69 `expect()` sites and `RefCell` borrows in `eval/run.rs`, native stack overflow when `set_call_depth_limit(EXCEL_CALL_DEPTH)` is active, continuation/suspension resume invariants, `LAMBDA` recursion budget, and `CallableTable` owner-thread isolation.
6. **Slice 1A-6 — `calc-doc` Round-Trip Save Splicing & `calc-xml` Arena/Reader**
   - **Target:** `crates/calc-doc/src/save/{sheet.rs, array_metadata.rs, structural.rs, template_merge.rs, mod.rs}`, `crates/calc-doc/src/load/sheet.rs`, `crates/calc-xml/src/{xml.rs, tree.rs, ribbon.rs}`
   - **Focus:** Raw XML tag slicing (`array_metadata.rs:73-77`), 21 panicking paths in `save/sheet.rs`, `XmlTree` double-parse and arena growth on repeated `load`/`fragment`, and `calc-doc` round-trip integrity.
7. **Slice 1A-7 — Wire Codecs, `calc-doc-model` Persistence & `calc-formula-host` / `calc-verdict` Trust Boundaries**
   - **Target:** `crates/calc-doc-model/src/{root.rs, cells.rs, wire/}`, `crates/calc-formula-host/src/{file.rs, session.rs, rtd.rs}`, `tools/calc-verdict/src/{json.rs, verdict.rs, witness.rs}`
   - **Focus:** `serde_json` `arbitrary_precision` feature-unification fragility, `Arc::try_unwrap` expectations in `root.rs`, `Rc<RefCell<...>>` re-entrancy in `calc-formula-host/rtd.rs`, and verdict provenance enforcement.
