# DNA Calc Hosting API

Status: design, 2026-12-01. Owner direction of the same day; plan by lane hapi1 (Gemini Neon xhigh,
read-only review at `88492dd96`, `~/codex-runs/hapi1/plan.md` on dna-firehorse), reviewed and amended
by the coordinator (section 10). Nothing here is built yet. Epic dc-oiypi.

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
   Python, PowerShell; registration modes 0-2). The hosting API's in-process COM handoff does not
   replace it: a Python script may embed the engine through `dnacalc` or automate a running DNA Calc
   through COM, and both must work.

## 3. Where it sits

```text
 clients:  Rust | C / C++ | Python | .NET | CalcVBA standalone (Declare) | wasm (later)
              |         \______ C ABI library ______/
 face:     calc-hosting (portable) + calc-hosting-native (add-ins, COM handoff)   <- translates only
 seam 2:   HostRuntime + HostConfig: open books, registry, policy, mounts, add-ins, clock/locale/seed
 seam 1:   calc-host without UI: HostSession, SessionCommand, CommandIngress, CalculationDomain,
           WorkbookAutomation (the object-model owner), bulk range I/O
 engine:   calc-engine, calc-doc-model, calc-fml, calc-func, calc-doc, calc-vba / CalcVBA
```

**The skin layer is the wrong seam.** `SkinIntent`, `HostDelta` and the skin receipts
(`crates/calc-host/src/session.rs:145-246`, `59-141`) carry selection, active cell, undo grouping,
layout edits, macro checkpoints and render deltas. They stay the UI's interface and are never frozen
as an API.

**Two lower seams must be formalised first.** Both are clean-ups the code needs anyway:

- **Seam 1, a UI-free core.** `calc-host` depends on `calc-skin` (`crates/calc-host/Cargo.toml:29`),
  `HostSession` mixes selection and view state with transactions, and even `WorkbookAutomation`
  commits through `SkinIntent` (`crates/calc-host/src/automation/mutation.rs:185, 384, 491, 508`).
  `advance_observed` is crate-private in `HostSession` (`session.rs:2620`) and the random seed can
  only be set on the engine (`crates/calc-engine/src/state.rs:1290`), so the xtask harness reaches
  around the session. Split a UI-free `SessionCommand` from `SkinIntent`; move skin adapters into
  `calc-skin-host`.
- **Seam 2, an explicit runtime.** Open workbooks, files and policy live in thread-locals:
  `BOOKS`/`OPENER_EVENTS` (`crates/calc-host/src/automation/books.rs:104, 131`), `EVENT_SESSION`
  (`automation.rs:154`), `FILES` (`crates/calc-vba/src/files.rs:16`), `ACTIVE`
  (`crates/calc-vba/src/policy.rs:27`), the worker's clock (`apps/dna-calc-worker/src/workbook.rs:108`).
  `Books::drop` leaks every open workbook (`books.rs:100`, `mem::forget`). `CalculationDomain` and the
  VBA `BookFactory` are two registries of open books. `AddinHost::new` needs a desktop `Shell`
  (`crates/calc-addin-host/src/host.rs:80-94`), and `FileSession::new` picks the OS persona from the
  build target (`files.rs:24-33`), which blocks a Windows persona on Linux. Six drivers assemble
  session, events, automation, files and add-ins by hand. A `HostRuntime` owning all of it, with a
  `HostConfig` builder, replaces them.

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
