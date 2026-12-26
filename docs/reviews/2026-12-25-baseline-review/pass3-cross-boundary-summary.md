# Pass 3 — Concurrency, Async & Cross-Boundary Audit Summary

Pass 3 audited the 5 major architectural seams across `DnaCalc`, `CalcVBA`, and `CalcForms`, specifically targeting:
1. **Locking, Deadlocks & `RefCell` Re-entrancy** (across STA message pumps, COM/XLL/VBA callbacks, and parallel recalc).
2. **Async, Coroutine & Pump Cancellation Safety** (`corosensei`, JSPI WASM coroutines, nested Win32/GTK/Cocoa message pumps, `std::thread::scope` recalc).
3. **Channel, Queue & Backpressure Bounds** (`dnacalc serve`, surrogate IPC, debug agent, RTD/async queues).
4. **Verification of all 113 Cross-Crate Assumptions** logged in Pass 2 against actual caller and callee implementations.

**Detailed Seam Reports:**
- [p3-a-core-calc-doc.md](pass3/p3-a-core-calc-doc.md) — Seam 3A: Core Calculation & Document Pipeline
- [p3-b-host-ffi-com-xll.md](pass3/p3-b-host-ffi-com-xll.md) — Seam 3B: Host, COM, XLL, Add-in, Surrogate & FFI Boundary
- [p3-c-calcvba-seams.md](pass3/p3-c-calcvba-seams.md) — Seam 3C: CalcVBA Internal Concurrency, Coroutines, COM, JIT, HAL & Services
- [p3-d-vba-forms-crossrepo.md](pass3/p3-d-vba-forms-crossrepo.md) — Seam 3D: DNA Calc ↔ CalcVBA ↔ CalcForms Cross-Repo Runtime & Forms Seam
- [p3-e-apps-skin-webview.md](pass3/p3-e-apps-skin-webview.md) — Seam 3E: Cross-Platform App, Skin Wire, Desktop WebView, Loopback/MCP Servers & JS/Office.js

---

## 1. Cross-Boundary Findings by Seam (48 New / Elevated Findings)

| Seam | Critical | High | Medium | Low | Headline Cross-Boundary Risks |
|---|---:|---:|---:|---:|---|
| **3A — Core Calc & Doc** | 1 | 4 | 3 | 1 | Uncapped `MAP`/`REDUCE`/`SCAN`/`PIVOTBY` 550 GB OOM; VBA-reachable `CustomXMLNode` OOB panic / `XmlTree` stack overflow / dup `xmlns`; iterative recalc swallowing `excel_overflow_number()` `NaN` deltas via `f64::max`; `GEOMEAN` `+Inf` contract break; uncapped `REGEXREPLACE` published into `calc-engine`. |
| **3B — Host / FFI / COM / XLL / Surrogate** | 3 | 4 | 2 | 0 | OneCalc surrogate-to-controller privilege escalation (`ReadRecent`/`WriteInPlace`/`StoreMacroLevel`/`OpenInDnaCalc`); `dna-onecalc-desktop` complete `MacroSecurity::Off`/`Guarded` bypass on `.xlam`; `dna-calc-desktop` Windows STA `Projection`/`XllHost` leak past `CoUninitialize()`; missing `fnclex` before x87 CW restore; surrogate `Refusal::Parent` deadlock & unbounded drain; `NativePanes` positive HRESULT & re-entrancy panic. |
| **3C — CalcVBA Internal** | 3 | 6 | 3 | 0 | Same-thread re-entrant `Mutex<WindowsComClientState>` deadlock across 8 live COM call sites; `NestedHost(*mut Session<'static>)` unwind UAF in `Vm3::run_in_frame`; unwind frame-stack corruption + dangling `VT_BYREF` escape in `automation/events.rs` ↔ `JitEventExecutor`; public IR verification bypass (`prepare_image_session`, `Vm3::link`, `compile_image`); `ScopedCallbacks`/`declare.rs` `Box`-move provenance UB; early-bound `slot_thunks` UDT type confusion. |
| **3D — DNA Calc ↔ CalcVBA ↔ CalcForms** | 0 | 6 | 2 | 1 | `<xdr:row>4294967295</xdr:row>` → `HostState::anchor_rectangle` 4.29B-iteration CPU DoS; `@formletters` `LetterWidths::read` 4.29B-iteration CPU/OOM DoS; contradictory COM refcount ownership on `bind_native_dispatch_*`; compiled `.image` ABI lacks schema digest & declaration parity; unbroken cross-repo VBA code injection chain (`calcvba-office::valid_name` → `CalcForms`); VBA debugger permanent listener death, STA shutdown hang & break-mode re-entrancy. |
| **3E — Apps / Skin / WebView / Servers** | 0 | 6 | 3 | 0 | `dnacalc --sandbox` Landlock over-broadening (`$HOME` `W+X`, parent dirs, ambient `mounts.toml`); `dnacalc serve` cross-tab UserForm hijack & modal owner-thread starvation blocking tabs/agents; unpacked desktop Office Add-in `entry.metadata()` symlink traversal + loop stack overflow; `FormulaPolicy`/MOTW bypass on `Workbooks.Add(Template:=...)` & pre-clamp `Workbook_Open`; `SkinHost::form_input_came` guaranteed `RefCell` panic + `App::tick_server` holding `self.skin.borrow()` across COM `post_to`. |
| **Total Pass 3** | **7** | **26** | **13** | **2** | **48 cross-boundary findings** |

---

## 2. Pass 2 Cross-Crate Assumption Verification Ledger (113 Assumptions Checked)

| Seam | Assumptions Checked | Verified Clean | Partial | Violated / Refuted |
|---|---:|---:|---:|---:|
| **3A — Core Calc & Doc** | 24 | 10 | 6 | 8 |
| **3B — Host / FFI / COM / XLL** | 22 | 11 | 4 | 7 |
| **3C — CalcVBA Internal** | 36 | 13 | 13 | 10 |
| **3D — VBA / Forms Cross-Repo** | 14 | 3 | 3 | 8 |
| **3E — Apps / Skin / WebView** | 17 | 9 | 3 | 5 |
| **Total** | **113** | **46 (41%)** | **29 (26%)** | **38 (34%)** |

### Notable Verified-Clean Concurrency & Architectural Invariants
These high-concern seams were **verified sound** during Pass 3 and do **not** require speculative rewrites:
- **`calc-engine` parallel recalc lock graph (`Lines`, `Line`, `SpanMemo`, `observations`, `AffectedSets`):** Strictly acyclic — no cross-lock deadlock. `NumericMode`/`ANSWERING` TLS, `FloatStatus` isolation, `FunctionCallScratch::abandon()`, and `NameCalculationWork` cancellation/drain are sound.
- **CalcVBA VM3 vs JIT parity rule:** Zero silent JIT→VM3 fallback exists anywhere in `calcvba-jit` / `calcvba-host` / `calcvba-engine` / `calcvba-service`.
- **CalcVBA `calcvba-comhost` thread guard:** `calcvba-runtime::class_dispatch` enforces `RPC_E_WRONG_THREAD` *before* touching `MemberInvoker`/TLS; `calcvba-jit/src/native.rs` clones all owning `ByVal` `[in]` arguments cleanly; `TypedStack` boxes `Activation` safely.
- **CalcForms `wait::request()` non-parking contract:** `Pump` drops its `MutexGuard` before coroutine suspension, and `calc-vba/src/calcforms.rs` drops `RefCell` borrows before `FormView`/`PageLink` calls; `GdiClassicShaper`'s `assert_eq!(FontId)` is isolated to `calcforms-bootstrap` (not `dna-calc-desktop`).
- **DnaCalc COM vtable codegen & platform hardening:** All 360 generated COM interfaces match ABI types; `RtdNotices` is lock-free and thread-safe; `prepare_process()` runs single-threaded before thread spawns; `Boa` is strictly gated to `Unguarded`; `loopback::answer_post` terminates cleanly and MCP tools enforce proposal-only/read-only boundaries; `serde_json/arbitrary_precision` is absent across the entire Cargo feature graph (including `--all-features`); `pulldown-cmark` escapes raw HTML; `rkyv` has zero runtime deserialization/`*_unchecked` calls; `calcvba-ovba::cfb` rejects FAT loops and bounds RLE decompression.
