# DNA Calc Hosting API

Status: design, 2026-12-01. Owner direction of the same day; plan by lane hapi1 (Gemini Neon xhigh,
read-only review at `88492dd96`, `~/codex-runs/hapi1/plan.md` on dna-firehorse), reviewed and amended
by the coordinator (section 10). Epic dc-oiypi. Built since 2026-12-24: the three C libraries of
section 0, which decides where it differs from the plan below.

## 0. The three C libraries (owner, 2026-12-24)

| Library | Crate | What it is |
|---|---|---|
| `dnacalc_functions` | `crates/calc-ffi-functions` | worksheet functions, straight on `calc-func`: no formula parser, no text formulas |
| `dnacalc_formulas` | `crates/calc-ffi-formulas` | one formula: value, steps, errors, editor help; contains the first |
| `dnacalc` | `crates/calc-hosting-ffi` | workbooks, files, macros, the object model by name; contains the second |

The headers are the contract: `include/*.h` in each crate. Everything begins with `dna_`, which the
owner keeps for now. The wrappers live in `crates/calc-hosting-ffi`: `python/`, `dotnet/`,
`powershell/`, `vba/`, `js/`. For people and agents who use them: `docs/guide/libraries/`. `generate.py` writes the function names of the wrappers from the catalogue.

- **Text** is UTF-16, inside DNA Calc and across the C boundary in both directions: cells, names, addresses,
  formulas, paths, errors. No setting changes it (owner, 2026-12-24: a setting is dangerous, build a pit of
  success). Its C type is `dna_char`, which a compiler does not take for `char`. UTF-8 goes only through
  `dna_from_utf8` and `dna_to_utf8`, which convert the whole text or refuse. `calc-ffi-functions/tests/text.rs`
  holds these rules.
- **The processor** (dc-vnkxi): four x87 instructions of Intel and AMD differ, mostly in the last bit, so
  `dna_settings.processor` chooses whose bits an engine gives: this machine's own, or the software model of Intel's
  or of AMD's. A model gives the same bits on every platform; the default does not, because it is the machine's
  own where there is one, as in Excel, the Intel model on a Mac with an Apple processor, and the AMD model elsewhere. "This machine's" where the library
  cannot use it is refused, never replaced. The choice covers the functions, formulas and workbooks of the
  engine for its life; no file remembers it. `dna_processor` tells which is in use. Every wrapper has it as one
  optional setting; the COM server has it as a property of its application. The shape is ours and the owner may change it.
  Models: docs/design/x87-in-calc-func.md.
- **The Excel version** (dc-ztvv.26): a few functions answer differently from one version of Excel to the next, so
  `dna_settings.excel_version` chooses whose answers an engine gives: 2611, the name Microsoft gives the version, or 0
  for the newest known. A version that the library does not know is refused, never replaced. It has the reach of the
  processor, `dna_excel_version` tells which is in use, and the wrappers carry it in the same way. Which versions and
  which changes: docs/design/excel-versions.md.
- **C# names** begin with `DnaCalc` for now (`DnaCalcEngine`, `DnaCalcWorkbook`), because `Engine`, `Formula`
  and `Workbook` clash with other libraries; the owner is still choosing between that and `Dna`.
- **C# values** follow Excel-DNA (`DnaCalcError`, `DnaCalcEmpty`, `object[,]` from 0), and
  `ExcelDnaNames.props` gives them Excel-DNA's names as aliases. `DnaCalc.Excel` gives
  the object model with the names of Microsoft.Office.Interop.Excel and COM's values, without COM.
- **Windows** has 32-bit and 64-bit builds from one source, and answers must be the same bits: 32-bit
  x86 uses the processor's x87 as 64-bit does. The calling convention is `extern "system"`, which is
  stdcall on 32-bit Windows because VBA's `Declare` needs it. 32-bit has smaller limits for large
  arrays, no VBA JIT and no native add-ins.
- **VBA** reaches the library through `Declare` (`vba/DnaCalc.bas`), in Excel's VBA, in CalcVBA and in a
  program that CalcVBA compiles. The module stays within what CalcVBA's `Exe` target compiles: no
  `LSet` of records and no ByRef elements. `dna_copy` exists for it.
- **COM** (owner, 2026-12-24; dc-nqe35): `dnacalc.dll` is itself an in-process COM server, over
  `calc-com-host`. `regsvr32 dnacalc.dll` registers it for the current user, for clients of the library's own
  bitness, and `regsvr32 /u` takes that back; its type library gives VBA's Tools > References and other
  early-bound clients the object model. It is activated only as DNA Calc: ProgID `DnaCalc.Application` with our
  own CLSID, never `Excel.Application`, whatever language the client is in. (`Application.Name` stays
  "Microsoft Excel", as in the program, because code written for Excel compares it.)
  - Each `CreateObject` makes an application of its own that starts with no workbook, as a started Excel does, and
    ends when the client lets go of the last object. `calc_host::automation::ProgramAutomation` is that
    application's object model; it is not tied to COM.
  - `Workbooks.Open`, `Add`, `Close`, `Workbook.Save`, `SaveAs`, `SaveCopyAs` and `Saved` work, with events. There
    is no one to ask, so `SaveAs` over an existing file is an error unless `DisplayAlerts` is False. There is no
    window, so `Visible = True` is an error that says so.
  - Macros of an opened file run Guarded, and `Application.Run` calls them.
  - The program and the library share the class. Where both are registered, `CreateObject` gives the library, in the
    client's process; a client that asks for a local server gets the program. Each keeps what the other needs when
    it is unregistered.
  - `Application.DnaCalcProcessor` is a property of ours: whose processor's last bits the application calculates. It
    reads 1 (this machine), 2 (Intel) or 3 (AMD) and also takes 0 for the default, the numbers of
    `dna_settings.processor`. Setting it calculates every open workbook again, in manual calculation too. The type
    library does not have it, because that describes Excel's interfaces, so a client reaches it by name:
    `CreateObject` in a script, `As Object` in VBA. The program's own COM server does not have it yet.
  - `Application.DnaCalcExcelVersion`, ours in the same way, reads and takes the version of Excel whose answers the
    application gives, 2611 for one, and takes 0 for the newest known. `Application.Build` then gives that version's build.
  - `tests/com_client.c` checks all of this from C on Windows, and `examples/loan.vbs` is a script.
- **JavaScript** (`js/`, trial) is the same three C libraries compiled for `wasm32-unknown-unknown`, with no
  binding generator: `js/library.js` reads and writes `dna_value` in the module's memory, as the Python wrapper
  does. The module imports three functions: the clock, the words of a fault, and the call of a program's own
  function. A blank is `null`, an argument left out `undefined`. A `Date` goes in as it reads on the clock there. A
  fault ends the module, because WebAssembly cannot unwind. The object model is by name only; Office.js's
  names come later. The `.wasm` files are built, not kept:
  `cargo build --profile web --target wasm32-unknown-unknown -p calc-ffi-functions` and copied to `js/`.
- **On real Windows** (24 Dec 2026, 64-bit and 32-bit, en-ZA): the C examples, the COM client in C, `regsvr32`,
  VBScript and Windows PowerShell pass. Of 31,020 calls one differs in its last bit from the list made on an Intel processor, and equals
  the list of the `x87-amd` build: the x87 instructions differ by the processor's maker, for Excel too
  (docs/design/x87-in-calc-func.md).
- **Open:** a build with the Microsoft compiler, and a macOS build; Excel's VBA with `DnaCalc.bas`; in the functions library, EDATE and its like refuse an array
  beside a range; `$sheet.Cells.Item(r,c) = x` fails in PowerShell without COM; `calcvba-cli run-project`
  on Linux has no option that names the folder of a `Declare` library (a compiled program does find it).
- **A cell that DNA Calc cannot calculate** has kind `DNA_EMPTY` and state `DNA_UNSUPPORTED` in C. The wrappers give it a
  value of its own (`Unsupported`, `DnaCalcUnsupported.Value`; `DnaCalc.bas` raises an error), because plain empty would be
  a wrong answer that nobody notices. `dna_why` has the reason, still in the engine's own words.
- **Packages** (`cargo xtask libraries`, tools/xtask/src/libraries.rs; the Windows DLLs with link-time optimisation, without
  which they keep all unused code): builds the three libraries for Linux (glibc 2.28 and
  later), 64-bit and 32-bit Windows and WebAssembly, makes the packages in `target/libraries/packages`, installs each one on Linux as a
  user would, and runs every sample and every example of the guide against its recorded output
  (`examples/expected/`). The nightly build runs it. `cargo xtask check` runs `--quick` when one of the three
  crates was touched on Linux: this machine's build, without Windows and JavaScript. A missing tool is named as "not run".
- Publishing to PyPI, NuGet, npm, PowerShell Gallery or a GitHub release waits for the owner's yes. What each place needs:
  `deploy/libraries.md`.

## 1. Two binding interfaces

DNA Calc offers two ways in for integration and hosting:

| | The Excel object model | The hosting API |
|---|---|---|
| Defined by | Excel | us |
| Shape | `Application`, `Workbook`, `Range`, ... member by member (`calc-object-model` descriptor, `ObjectModel::invoke`) | sessions, bulk typed buffers, calculation driving, host configuration, diagnostics |
| Reached through | COM on Windows, in process and out of process (API_FACES 3.3); in-process binary COM off Windows as an opt-in (dc-17spk.14); the C API `xlc*` face; Office.js; VBA | a Rust crate, one C ABI library, Python and .NET packages |
| For | code written for Excel: VBA, .NET and Python Office automation, C++, COM add-ins | embedding the engine: high-throughput testing, calculation driving, servers and pipelines, test hosts that set up a Windows persona on Linux |
| Changes when | Excel's behaviour is measured | we need it (versioned, section 6) |

The hosting API is the "hosted engine" story: an optimised engine with Excel's full calculation,
full VBA (CalcVBA) and add-ins as each platform supports them, driven without a user interface. It
is the whole system, not a function library: `docs/design/calcfunc-bindings.md` (worksheet
functions over caller values, `calc-func-ffi`) stays a separate, smaller package.

Both interfaces reach **one** session. A hosting session hands out the object-model root for the
same workbooks, so a caller can configure and bulk-load through the hosting API, run VBA or COM
code through the object model, then read results back in bulk.

## 2. Rules

1. **Translate only.** The hosting API is a fourth face beside COM, the C API and Office.js
   (API_FACES 1.1 rule 4). It holds no workbook, evaluator, dependency graph, registry or event
   switch of its own, and commits through the same `HostSession` transaction point as the others.
2. **No more than Excel.** Workbook and formula semantics are Excel's. The hosting API adds speed
   (bulk buffers), control (calculation stepping, budgets, determinism) and observation
   (timings, provenance, audits), never new behaviour. Bulk raw writes follow the C API's
   `xlSet` (values without entry parsing), which Excel has.
3. **Configuration is environment only.** Host knobs set what Excel would read from its machine:
   OS persona, paths and mounts, clock, locale, random stream, class tables, Guarded level, add-ins.
4. **Guarded by default.** A hosted session starts Guarded (CODE_EXECUTION_POLICY); Unguarded is an
   explicit opt-in in the host configuration, audited like any grant.
5. **Out-of-process COM stays a face of its own (owner, 2026-12-01).** On Windows the Excel object
   model is also callable out of process, as Excel's is (API_FACES 3.3: `CreateObject`, `GetObject`,
   Python, PowerShell; registration modes 0 and 1). The hosting API's in-process COM handoff does not
   replace it: a Python script may embed the engine through `dnacalc` or automate a running DNA Calc
   through COM, and both must work.

## 3. Where it sits

Revised 2026-12-01 after the owner's objections and the review of `docs/architecture/HOST_LAYERS.md`
(dc-k4jeh), which holds the detail: the skin is a face beside COM, not a layer of its own; view state
(windows, selection, active cell, scroll, zoom) is Excel object-model state and lives in the runtime;
the runtime is built first and every face, the page included, attaches to it.

```text
 clients:  Rust | C / C++ | Python | .NET | CalcVBA standalone (Declare) | wasm (later)
              |         \______ C ABI library ______/
 faces:    calc-hosting (+ native)   COM | C API xlc | Office.js | VBA   calc-skin-host (pages,
           <- all translate only ->  over tier 1                          viewer: tier 3)
 tier 1:   ExcelObjectModel, one per runtime, a scoped facade per caller   (on demand)
 seam 2:   HostRuntime + HostConfig: workbooks, application state, policy, user functions,
           mounts, clock/locale/seed, call stack, ONE command entry execute(Actor, Command),
           prepare/commit, ONE change feed
           tier 2: the window table (windows, selection, scroll, zoom, panes)  (on demand)
 seam 1:   HostSession per workbook: authored model, calculation, history, events, bulk I/O;
           no UI and no live view state
 engine:   calc-engine, calc-doc-model, calc-fml, calc-func, calc-doc, calc-vba / CalcVBA
```

The hosting face reaches seam 2 directly. It does not need tiers 1-3: a hosted session gains the
object model, the window table and a visible window (a viewer process attached over the skin wire)
only when asked, on the running runtime, with identical results either way (HOST_LAYERS section 6,
dc-j5c2s).

**The skin wire is not this API.** `calc-skin` (batches, previews, frames, tiles) is the pages'
face onto the runtime, like COM is VBA's. It is never frozen as the hosting API, and `SkinIntent` is
deleted once the runtime's commands replace it in the log (HOST_LAYERS 5.5).

**What M1 did and what is left.** Landed: `calc-host` no longer depends on `calc-skin`
(`a65002cdc`); `SessionCommand` and `execute` (`cd83fb822`), with automation committing through it
(`3b47ea41e`); public `advance` and the seed on the session (`56f81ef90`); `HostRuntime` owning the
open workbooks in place of the `BOOKS` thread-locals (`4a176abd2`). Left, in the order of HOST_LAYERS
section 8: the construction inversion (runtime first; one object model per runtime; application
state and windows in the runtime; the skin host over the runtime; COM published with no page), then
the log typed as runtime commands and `SkinIntent` deleted (dc-jq042), one book registry
(dc-9cbv9), and the remaining frame and depth thread-locals replaced by the runtime's call stack
(the list is in HOST_LAYERS 3.4; dc-87f1t moved `EVENT_SESSION`, `FILES` and the VBA policy). Still true from the original plan: `AddinHost::new` needs a desktop
`Shell` (`crates/calc-addin-host/src/host.rs:80-94`), `FileSession::new` picks the OS persona from
the build target (`crates/calc-vba/src/files.rs:24-33`), the thread's default runtime is leaked at
thread exit by design (`crates/calc-host/src/automation/books.rs:178-179`), and the drivers assemble
session, events, automation, files and add-ins by hand (HOST_LAYERS 4.1-4.6).

## 4. Scope

| Area | Exists | Missing |
|---|---|---|
| Sessions, threading | `HostSession` (`!Send`), parallel evaluation threads, CalcVBA owner-thread rule | `HostRuntime` with clean drop; owner-thread guard (`WrongThread`); opt-in owner thread with CalcVBA's 256 MiB stack |
| Open, save | `HostSession::open`, `OpenReport`, save with cache policy, all Excel formats calc-doc reads | open-time origin and macro-grant policy outside the apps; in-memory create and reset without a zip round trip |
| Bulk I/O | `CellEdit`, `project_values`, `ProjectedValue` provenance | packed rectangular and sparse writes (`xlSet` semantics and entry-parsed text) and reads: value tags, provenance tags, IEEE bits, UTF-16 pool; `-0.0`, subnormals, lone surrogates preserved |
| Calculation | modes, scopes, budgets, admission and completion receipts (RECALC_CONTRACT), `advance_observed` in the domain | public stepping on the session; seed on the session; per-phase timings; one deterministic preset (clock, locale, seed, threads) |
| Events, deltas | workbook event observers, cancellable `BeforeSave`/`BeforeClose`, `ValueDelta` | a non-UI change feed (pull queue); a synchronous callback only where Excel's event is cancellable |
| User functions | one `CallableTable`, `UserFunction` with async steps | layered providers (host, workbook VBA, add-ins) instead of whole-table rebuilds; callback adapters for C, Python, .NET with panic firewall |
| Add-ins | `AddinHost` (XLL, COM, VBA `.xlam`, JS), Office.js executor, Guarded levels | shell-free add-in host for headless and Linux; Guarded on VBA add-ins; uniform `NotAvailableHere` where a platform lacks a kind |
| Host configuration | host options, clock, file locations, host profiles, CalcVBA `HostPolicy` (Windows persona, mounts, env, codepage), type-library table | one `HostConfig` builder (no thread-locals, no CLI-only TOML); class-table API (PORTABLE_EXECUTION 5, `--com portable`); locale and random injection |
| Diagnostics | open reports, calc events, formula and object-model audits, CalcVBA audit, portability scan, precedents | one audit collector; phase timings; one refusal and coverage summary |

## 5. One session, two faces

- Rust: `runtime.object_model()` / `workbook.object_model()` return the same `ObjectModel` the COM
  face projects.
- C ABI: `dnacalc_acquire_application(session, &idispatch)` returns the COM `Application` through
  `calc-com-host` (Windows today; off Windows with dc-17spk.14; `NOT_AVAILABLE_HERE` elsewhere).
- Never duplicated: evaluator and graph, authored model, the commit point, `ReferenceTracker`,
  `CallableTable`, member semantics, Guarded and portability policy and audit, the book registry.

## 6. Packaging and names

Names are the owner's call (section 9). The proposal:

| Piece | Name | Notes |
|---|---|---|
| Family (docs, releases) | DNA Calc bindings (`dnacalc-bindings`) | the full system; `calcfunc-bindings` stays the function-only family |
| Rust, portable | `calc-hosting` | wasm32-clean |
| Rust, native | `calc-hosting-native` | add-ins and the COM handoff |
| C ABI | `dnacalc-hosting-ffi` -> `dnacalc.dll`, `libdnacalc.so`, `libdnacalc.dylib`, `dnacalc.h` | also a generated `dnacalc.bas` of `Declare PtrSafe` lines for CalcVBA standalone |
| Python | `dnacalc` (`import dnacalc`) | PyO3 `abi3`, NumPy buffers, GIL released while calculating |
| .NET | `DnaCalc.Hosting` | P/Invoke over the C library, `SafeHandle`, `Span<T>`, COM handoff as an RCW |
| JavaScript | `@dnacalc/hosting` | later, over wasm32 |

ABI conventions follow `calcfunc-bindings.md`: fixed-width value tags paired with provenance tags,
row-major packed buffers, caller-owned inputs, opaque result handles with free functions,
`catch_unwind` at every entry, status codes kept apart from Excel cell errors (`Ok`,
`BindingError`, `WorkbookError`, `NotModeled`, `PolicyDenied`, `NotAvailableHere`, `WrongThread`,
`Cancelled`). One shared value-wire crate serves both families.

Stability tiers: 0 experimental (`v0.x`, exact ABI version and struct-size checks); 1 stable core
after milestone M5 (additive only); 2 platform-optional parts probed through a capabilities call.

## 7. Drivers that move onto it

| Driver | Today | Buys |
|---|---|---|
| `apps/dnacalc` CLI | hand-built session, events, files, TOML mounts | full `HostConfig`; first consumer |
| `tools/xtask-harness` (compare, scenario, bench, fidelity, VBA cases) | six open paths; reaches around the session | one route, the application route; same counts before and after |
| Touchstone | Excel workers only | an in-process DNA Calc engine beside Excel for the same batches |
| desktop `--engine`, `dna-calc-worker` | private multi-book, VBA, clock and UDF wiring | one bootstrap; Office.js against `workbook.object_model()` |
| CalcVBA standalone | none | proves the C ABI through `Declare`, and the COM handoff |
| benchmarks | per-tool timing | one measured path for "a very optimised engine" claims |

## 8. Milestones

Dependency order; each ends with an acceptance test. No dates.

1. **M1, UI-free core and explicit runtime.** `SessionCommand` split from `SkinIntent`; `calc-host`
   without `calc-skin`; public stepping and seed; thread-locals replaced; one book registry; no leak.
   *Accept:* the architecture check passes with `calc-host` forbidding `calc-skin`; two runtimes on one
   thread link and drop workbooks with no cross-talk (drop counters); every existing test green.
2. **M2, `calc-hosting` and `HostConfig`.** Runtime, workbook handles, config builder, audit sink,
   change feed, layered user functions, phase timings; shell-free add-ins and class table in
   `calc-hosting-native`; `FileSession` persona from configuration.
   *Accept:* on Linux, a Windows-dialect `.xlsm` with drive mounts, `Scripting.Dictionary`, a pinned
   clock, locale and seed, a Rust user function and a Guarded denial runs twice with bit-identical
   results and audits; `calc-hosting` builds for wasm32.
3. **M3, bulk buffers and internal drivers.** Packed typed writes and provenance-keeping reads;
   `apps/dnacalc` and the xtask harness moved over.
   *Accept:* corpus and scenario runs give the same pass, fail and refusal counts as before; a
   100k-cell round trip keeps `-0.0`, subnormals, lone surrogates and all provenance tags; a
   benchmark records bulk write, recalc and read throughput against the per-cell COM path.
4. **M4, the C ABI, the COM handoff and CalcVBA standalone.** Library, header, `.bas`, version
   checks, owner-thread guard, C user functions, pull event queue, `dnacalc_acquire_application`.
   *Accept:* one C test opens, bulk-writes, recalculates, reads with provenance, calls a C user
   function, edits through COM `Range.Value` and drains the audit on one session; a standalone
   CalcVBA program does the same through `Declare` on Linux and Windows.
5. **M5, Python and .NET, and Touchstone.** Wheel and NuGet; Touchstone's in-process engine adapter.
   *Accept:* one Touchstone batch runs against Excel and `dnacalc` side by side on Linux and Windows;
   a .NET test does a bulk recalculation, a Guarded VBA audit and a COM handoff on one runtime.
6. **M6, desktop and worker convergence; wasm later.** Desktop `--engine` and the worker on
   `calc-hosting`; Office.js against the handed-out object model.
   *Accept:* their acceptance suites pass with no duplicated bootstrap.

Architecture rules (`tools/xtask/architecture.json`, added in M1-M2): `calc-host` forbids the skin
crates and the hosting crates; `calc-hosting` is portable and forbids skin, desktop platform,
verdict and native add-in crates; the FFI crate's direct dependencies are only the hosting crates
(and `calc-com-host` for the handoff); OneCalc, the add-in hosts, `calc-verdict` and
`calc-object-model` never depend on hosting crates.

## 9. Open questions for the owner

1. **Names** (section 6): `dnacalc` for the C library and the Python package, `DnaCalc.Hosting` for
   .NET, `calc-hosting` for Rust; or `dnacalc-host` throughout as hapi1 proposed.
2. **Threading of the C ABI:** strict caller-thread affinity by default plus an opt-in owner thread
   (recommended), or only one of them.
3. **Python over PyO3 directly** (recommended, as in calcfunc-bindings) or a thin layer over the C
   library first.
4. **One value-wire crate shared with `calc-func-ffi`** from M4 (recommended).

## 10. Coordinator review of the plan

The plan is sound and its code claims check out (spot-checked at `adf5db335`: the `calc-skin`
dependency, the five thread-locals, the `mem::forget` leak, crate-private stepping, the engine-only
seed, automation committing through `SkinIntent`, the shell-bound add-in host, the hard-coded file
persona). Amendments made here:

- **Names.** "host" is already overloaded (`calc-host`, host profiles, CalcVBA's host API), so the
  public names say "hosting" or just "dnacalc" instead of `dnacalc-host`.
- **No more than Excel, made concrete.** Raw bulk writes are anchored on `xlSet`; provenance tags,
  timings and audits are observation, not workbook behaviour.
- **Guarded by default** for hosted sessions (rule 4), which the plan left implicit.
- **Performance is measured, not asserted:** M3 gains a throughput benchmark, and benchmarks move
  onto the hosting path (section 7).
- **Sequencing against live work.** M1 rewrites `calc-host` and `calc-vba` internals that engine
  lanes are editing (dc-hpng4 and neighbours in `session.rs` and `recalc.rs`). M1 starts when the
  current engine round has landed, in small commits with the full check after each, and no other lane
  in `calc-host` at the same time.
- **What M1 and M2 buy even without bindings:** the leak fix, one book registry, a Windows persona on
  Linux for the portability work (PORTABLE_EXECUTION), and one harness route. They are worth doing
  first on their own merits.

## 11. Tracking

Epic dc-oiypi; milestones M1 dc-nm4hb, M2 dc-6t02m, M3 dc-j9ogm, M4 dc-gxib3, M5 dc-075t5, M6 dc-xmofo, each blocking the next.
The plan's bead list (UI-free `SessionCommand`; explicit `HostRuntime`; shell-free `AddinHost`;
`calc-hosting` with `HostConfig`; bulk buffers; architecture rules; driver migration; C ABI and COM
handoff; CalcVBA standalone test; Python and Touchstone; .NET; desktop and worker convergence) maps
onto M1-M6.
