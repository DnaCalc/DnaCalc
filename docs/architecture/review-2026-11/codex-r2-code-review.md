# Codex code review r2 (2026-11-11): VBA trust, capability policy, corpus tooling

The review as written by Codex on 2026-11-11 (static review at DnaCalc `7a3e51c`, CalcVBA `5cb4e0d`), copied
from kode-fi `~/reviews/r2/review.md` on 2026-12-08 for dc-hgie and dc-7jz5. The text below the line is
unchanged. The reconciliation against the code of 2026-12-08 is the last section.

---

# Review: 2026-11-11 trust, capability policy and corpus changes

Scope: the requested commits and their reachable callers at DnaCalc `7a3e51c` and CalcVBA `5cb4e0d`. Paths below start at this workspace. Static review only: no builds, cargo, tests, workbook execution, commits or tracker commands. Scenarios below are derived from the code, not executed reproductions. P1 = high priority; P2 = normal priority.

## 1. Workbook VBA trust

**Verdict:** The normal DNA Calc workbook and comparison routes require an explicit enable/unblock, a stored/pinned Unguarded setting, or an exact-package manifest entry before executing the project's VBA. I found no automatic execution bypass in those routes with the default policy. Stored Unguarded and the trust flag/environment variable are deliberately global grants. A page cannot change a pinned level: the server calls `MacroPolicy::choose`, which rejects it. Off still permits per-file enabling by design; the pin is not a prohibition on that action. Origin detection has gaps, and a grant's capability policy is not enforced by its consumer.

**T1 — P1: MOTW errors and alternate stream spellings fail open.**
- Location: `DnaCalc/platform/calc-platform-desktop/src/origin.rs:8–19`; `DnaCalc/apps/dna-calc-desktop/src/origin.rs:11–14`.
- Scenario: an existing Zone.Identifier containing non-UTF-8 bytes becomes `None` through `read_to_string(...).ok()`, and therefore Local. A path explicitly naming the default stream (`book.xlsm::$DATA`) gets another stream suffix appended, so the actual file's MOTW is missed. `zone_of` also accepts the first numeric `ZoneId` in any section: `[Other]\nZoneId=0\n[ZoneTransfer]\nZoneId=3` returns 0. These paths replace Unblock and its warning with ordinary Enable. This still requires an Enable click; it is not a no-click execution exploit.
- Fix: distinguish absent ADS from unreadable/malformed ADS; require Unblock for the latter. Normalize/reject explicit stream suffixes before reading the owning file's MOTW. Read bounded bytes, handle supported encodings, and parse the ZoneTransfer section and keys consistently, rejecting ambiguous duplicate values.

**T2 — P2: native opens do not consistently carry network/MOTW provenance.**
- Location: `DnaCalc/platform/calc-platform-desktop/src/origin.rs:26`; `DnaCalc/apps/dna-calc-desktop/src/app.rs:350–354`; `DnaCalc/apps/dna-calc-worker/src/server.rs:867–869`; `DnaCalc/apps/dna-onecalc-desktop/src/app.rs:217–225`.
- Scenario: DNA Calc checks origin for the startup-file substitution, but subsequent page file-input opens arrive as Unknown. A marked file selected there can be enabled without Unblock. A mapped network drive is explicitly missed by the syntactic UNC check. OneCalc's native picker passes only the ADS zone, so even an ordinary unmarked UNC file loses its network origin.
- Fix: use one native open result containing bytes, canonical file identity and FileOrigin for startup, dialogs and recents. Detect remote drive types as well as UNC spellings; carry FileOrigin through OneCalc too. Keep browser Unknown as an explicit browser limitation.

**T3 — P2: `ProjectGrant::policy()` is recorded but never applied.**
- Location: `DnaCalc/crates/calc-host-vba/src/lib.rs:292–303`; `DnaCalc/crates/calc-host-vba/src/trust.rs:121–130`; `DnaCalc/crates/calc-vba/src/policy.rs:68–74`.
- Scenario: a caller supplies `ProjectGrant::trust_all(..., VbaPolicy::Safe)`, but preparation loads the project under the ambient thread policy, which defaults to no wrapper. The Safe grant therefore permits the same native COM access as Full. Conversely, an ambient Safe policy can override a Full grant. The shipped `--macros safe` currently holds projects because `SAFE_AVAILABLE` is false; this finding does not claim that flag runs them on open.
- Fix: pass the grant's policy explicitly into project/session construction and retain it for that session. Remove the competing ambient authority, or use a scoped adapter with guaranteed restoration. Add an embedding-level case proving a Safe grant denies native activation independently of thread state.

**Good:** opening holds the project without compiling it; grant constructors are explicit; project preparation completes before registrations are published; repeated enable is idempotent. The corpus hashes the actual fixture before manifest lookup (`tools/xtask-harness/src/compare.rs:789`), handles linked workbooks through the same policy, and refuses enabled/unknown captured VBA without authorization. Flag precedence and server-side pin enforcement are straightforward. Safe's current unavailability is disclosed rather than silently advertised as protection.

## 2. CalcVBA capability policy

**Verdict:** Useful coverage of VBA built-ins, but Safe does not yet reliably exclude OS access. The DnaCalc exemption has a concrete native COM escape; compiler-time library resolution bypasses the wrapper. I found no separate direct `std::fs`/process implementation bypass in the inspected executable built-ins: ordinary file/process operations reach the gated HAL facets, and VM/JIT Declare invocations reach the FFI checks. Ungated descriptor binding currently just records descriptors; it does not itself load a DLL. Typed calls on an already obtained foreign object remain outside the policy.

**P1 — P1: `GetObject` turns the DnaCalc prefix exemption into arbitrary moniker binding.**
- Location: `CalcVBA/crates/calcvba-hal/src/capability.rs:535–545`; `CalcVBA/crates/calcvba-lib/src/host.rs:516–525`; `DnaCalc/crates/calc-vba/src/runtime/spreadsheet.rs:844–847`; `CalcVBA/crates/calcvba-com/src/windows_bridge.rs:415–425`.
- Scenario: in a Windows project with a COM reference, execute `GetObject(attacker_path_or_moniker, "DnaCalc.Application")` under Safe. Authorization sees only the class and exempts it. SpreadsheetHost forwards GetObject directly to platform COM. `bind_file_object` binds the supplied path; the class is only a metadata label. Thus a forged label allows native file/moniker activation with no denial or audit record. No registration of a DnaCalc class is needed. A path beginning `DnaCalc.` also passes when the class is omitted.
- Fix: exempt only exact, internally served CreateObject classes, resolved to host objects before platform delegation. Never exempt GetObject file/moniker binding by a string prefix or caller-supplied class label. Deny unknown host names without native fallback. Add Safe tests for both GetObject shapes and case variants.

**P2 — P1: compilation and triage load native type libraries outside the policy.**
- Location: `CalcVBA/crates/calcvba-engine/src/triage.rs:28`; `CalcVBA/crates/calcvba-symbol/src/provider.rs:177–184`; `CalcVBA/crates/calcvba-com/src/typelib_catalog.rs:201–224`; `DnaCalc/crates/calc-vba/src/events/types.rs:130–134`.
- Scenario: binding a project with a registered external reference reaches the catalogue's registry resolution and `LoadRegTypeLib`/`LoadTypeLibEx` before the runtime host is wrapped (`DnaCalc/crates/calc-vba/src/runtime/mod.rs:251,372`). Safe can therefore access native metadata files, including network-backed registrations, even if the program never executes an activation. `triage` has the same effect. None of this appears in O or is denied by PolicyHost. This is an OS-access gap; it is not evidence that every typelib load executes its DLL's code.
- Fix: make compiler resolution accept an explicit policy and approved metadata provider. Safe/triage should use inert, preloaded metadata or deny/audit native resolution before registry/file/network access. Apply the same rule to interface metadata lookups, not just initial resolution.

**P3 — P1: Full approvals do not authenticate the code actually executed.**
- Location: `DnaCalc/apps/dna-onecalc/tests/vba_corpus.rs:84–105,149–159,223–235`.
- Scenario: `approved_full` compares approval hashes with strings in `project.json`, not hashes of source bytes. Once an approval exists, modifying a module while leaving its manifest hash unchanged retains Full permission. On the XLSM route, replacing the embedded project also retains permission because the workbook/project bytes are not bound to those listed source hashes. The approval list is currently empty, so this is a latent bypass of future approvals, not a claim that today's corpus already escalates.
- Fix: read and hash the exact executable inputs before admission, execute those same buffers, and bind approvals to route, module identities/kinds, references/dependencies and actual project/workbook bytes. Reject missing/invalid hashes rather than comparing empty strings.

**P4 — P2: existing foreign COM objects can perform OS work without authorization.**
- Location: `CalcVBA/crates/calcvba-hal/src/capability.rs:512–515`; `CalcVBA/crates/calcvba-vm3/src/lib.rs:4841–4845`; `CalcVBA/crates/calcvba-jit/src/helpers.rs:4558–4559`.
- Scenario: an embedder supplies a foreign COM object as an argument/global/event payload, or an allowed host object returns one. A typed call on that object reaches native COM without any activation check or audit. Blocking CreateObject does not constrain such an object's file/process methods. This requires an existing foreign object; it is not an additional way for VBA to manufacture one from nothing.
- Fix: preserve provenance/permission on object handles and deny native dispatch in Safe unless explicitly approved. At minimum reject foreign objects at all Safe session boundaries and enforce that host object graphs cannot return them. Treat this as a documented embedding precondition until enforced.

**P5 — P2: a swallowed policy denial can still score as a corpus pass.**
- Location: `DnaCalc/apps/dna-onecalc/tests/vba_corpus.rs:286–301,320–321`.
- Scenario: `On Error Resume Next` swallows a denied operation and returns Excel's expected constant. The runner increments `policy_denied`, then also increments `matched`; it contradicts the contract at lines 20–22. Load-time denials are drained at line 260 but do not taint subsequent case scoring either.
- Fix: a denied case must count once as refused, with its audit attached, before value comparison. Carry initialization taint into cases, and reload/reset after a denial if later results would otherwise count as clean evidence.

**P6 — P2: lexical predictions have concrete false negatives.**
- Location: `CalcVBA/crates/calcvba-lib/src/triage.rs:505–507,542–578`.
- Scenario: `VBA.Interaction.Shell(...)` is skipped because Shell follows a dot. `Dim x As New Scripting.Dictionary` is never classified as activation. Inline `If ... Then Open ...` and statements after a colon do not reliably regain statement-start state. Project/XLSM corpus routes use this predictor, so an exercised denied call can make the runner's O-minus-P assertion fail instead of producing useful triage.
- Fix: derive fallback predictions from tokenized VBA syntax with qualified built-in and statement boundaries, including New/As New. When binding is unavailable, mark unresolved operations conservatively rather than claiming a sound over-approximation.

**P7 — P2: audit saturation can hide an observed capability.**
- Location: `CalcVBA/crates/calcvba-hal/src/capability.rs:200–204,266–271`.
- Scenario: request 1,024 distinct environment names, then request a file write. The new file-write key is dropped; `requested()` derives its set only from retained counts, so O omits fs.write even though it was requested and denied. The total denial count survives, but the reported capability set and O-minus-P evidence are incomplete.
- Fix: maintain requested/denied bitsets or per-capability counters independently of bounded detail keys, and preserve them across snapshot/drain. Report truncated details explicitly.

**Good:** one exhaustive NativeImplId table makes additions visible at compile time; gate-before-delegate prevents ordinary denied calls from reaching the inner host. Both backends use the same host boundary, including As New activation and Declare invocation. Stable denial codes, VBA error mapping and bounded audit detail are sensible. The added tests inspect no-side-effect behavior rather than merely checking returned errors. Full is opt-in for the new corpus policy, and no approvals are currently granted.

## 3. Corpus classification, selection and reader tolerance

**Verdict:** The ordinary save path copies preserved sheet parts and refuses explicit cell edits, removal and axis restructuring; I did not find a route silently deleting a preserved sheet there. Byte preservation alone does not preserve chart semantics after worksheet renames. Classification needs stronger resource admission and more honest/informative output before use on hostile or very large corpora.

**C1 — P1: resource limits apply too late and do not bound corpus-wide memory.**
- Location: `DnaCalc/tools/xtask-harness/src/classify.rs:1017,628,819–824,899,951–975`; `DnaCalc/tools/xtask-harness/src/capture_select.rs:181–186`.
- Scenario: `std::fs::read` allocates an arbitrarily large source before calc-doc's package limit rejects it. Accepted files are copied into another MemorySource for scanning and another for the simultaneous host load. Default jobs equals CPU count; each job admits 1 GiB parts/4 GiB expanded packages and disables the host formula-cell budget. Several compact, highly compressed cell-heavy files can exhaust memory. `catch_unwind` cannot recover allocator aborts. Every profile DOM and then its full JSONL string are retained; selection likewise materializes an entire JSONL DOM before reducing it.
- Fix: check source length before allocation or use FileSource, impose practical per-file expanded/cell limits and a shared memory/concurrency budget, and emit a typed over-budget record. Stream JSONL and accumulate summary counters incrementally; selection should reduce records while reading. Keep process isolation/time limits for hostile inputs.

**C2 — P1: renaming a source worksheet silently breaks a preserved chart's data references.**
- Location: `DnaCalc/crates/calc-doc/src/load/mod.rs:1956–1959`; `DnaCalc/crates/calc-doc/src/save/author.rs:396–402,1038–1039,1547–1548`.
- Scenario: a preserved Chart1 contains a series formula `Data!$B$1:$B$5`; rename Data to Inputs and save. Chart1's chart model was deliberately omitted, so the chart bytes keep `Data!…`. A sheet rename does not set the axis-structural guard, and the workbook sheet list is rewritten successfully. The sheet/ZIP parts survive, but Excel receives a chart whose source reference no longer names the worksheet. The current rename test only checks bytes/count, not reference correctness.
- Fix: rewrite references in opaque chart/dialog dependency parts for sheet renames/removals, or conservatively refuse those operations when their dependencies cannot be updated. Add a fixture with an actual chart series referencing the renamed worksheet and inspect saved formulas.

**C3 — P2: long malformed formula text can make the scanner quadratic.**
- Location: `DnaCalc/tools/xtask-harness/src/classify.rs:153–159,208`; `DnaCalc/tools/xtask-harness/src/formula_shapes.rs:244–251`.
- Scenario: an XML-valid part contains a huge `<f>` with repeated unmatched `[` or nested/unclosed `SUM(`. Each bracket searches the remaining suffix; each call rescans its suffix for a shape. XML depth limits do not limit formula text, and scanning happens before the host can reject formula length. A small compressed input can monopolize a worker even with `--no-host`.
- Fix: enforce a formula-text/work budget before analysis and use one stack-based pass to identify call/argument boundaries. Return a scan refusal when the budget is exceeded instead of retaining partial coverage as complete.

**C4 — P2: selection ignores dangerous operations in defined names and incomplete scans.**
- Location: `DnaCalc/tools/xtask-harness/src/classify.rs:749–767`; `DnaCalc/tools/xtask-harness/src/capture_select.rs:128–143`.
- Scenario: a workbook has `Fetch = WEBSERVICE("https://...")` as a defined name and a worksheet formula such as `SUM(Fetch,1)`. The live function appears in `names.functions`, but selection checks only top-level worksheet `functions`/features and accepts it. The same omission affects external references/add-in calls in names. Workbook/sheet scan errors also do not automatically disqualify an otherwise opened record, so absence of a detected hazard is treated as evidence of absence.
- Fix: check names as well as cells, aggregate all relevant execution surfaces, and require a complete scan before declaring a capture candidate. The capture executor should separately enforce macro/link/refresh restrictions; heuristic selection is not authorization.

**C5 — P2: the serialized classifier output never contains its reader build.**
- Location: `DnaCalc/tools/xtask-harness/src/classify.rs:971–988`.
- Scenario: `lines` is serialized first; `reader_build` is added to profiles afterward. `files.jsonl` therefore cannot distinguish reader outcomes before/after the tolerance commits, despite the promised build-keyed output. The later mutation has no effect on the saved JSONL.
- Fix: add build identity before serialization, preferably as part of constructing each output record or a versioned run envelope. Verify the serialized artifact rather than only the in-memory profile.

**C6 — P2: reader repairs disappear from the product and classification evidence.**
- Location: `DnaCalc/crates/calc-doc/src/load/mod.rs:1883–1916,1090`; `DnaCalc/tools/xtask-harness/src/classify.rs:863–881`.
- Scenario: a dangling relationship becomes an empty sheet, duplicate IDs are reassigned, or an inner-array formula is dropped. These are only recorded in `repairs()`; the classifier emits `opened: true` without repair details, and the application callers do not consume them. A reader repair is consequently indistinguishable from clean acceptance. Untouched source-preserving saves can also retain the original defective XML, so reopening can repeat the repair.
- Fix: expose repair kinds/counts and affected sheets/cells in classification and the host's open result, and show a concise repair notice. Define whether save normalizes repairs or preserves the defective source, and test/report that decision explicitly.

**Good:** reuse of the corpus walker avoids a competing inventory; package facts remain available when the model reader refuses a file. SHA deduplication and deterministic greedy selection are understandable. The time estimate is clearly a model. Calc-doc already limits entry counts and declared expanded sizes and checks actual inflation length, trailing DEFLATE bytes and CRC (`crates/calc-doc/src/zip/mod.rs:463–495`); these changes do not introduce an unlimited-inflation decoder. Reader tolerance is backed by authored control fixtures and recorded Excel observations. Explicit preserved-sheet save refusals are substantially safer than regenerating opaque sheets as empty worksheets.

## Five most important fixes overall

1. **P1:** remove the prefix-based GetObject exemption; allow only verified internal host objects.
2. **P2:** enforce policy during compiler/type-library resolution, including triage and interface lookups.
3. **P3:** bind Full approvals to actual executed bytes and the XLSM project, not manifest assertions.
4. **C1:** admit inputs before allocation and enforce a shared memory budget; stream corpus output.
5. **C2:** update opaque chart references on sheet rename/removal, or refuse the save before data semantics are damaged.

---

## Reconciliation against the code of 2026-12-08

Fixes landed in CalcVBA 7d554eb7 and DnaCalc 2141cb13 (lane sec1, 2026-11-12) and later work. Each finding was
re-read against DnaCalc master and CalcVBA master on 2026-12-08 (code reading; the Windows-only tests named
below were run on Windows on the dates given).

| Finding | State | Evidence | Remainder and owner |
|---|---|---|---|
| T1 | Fixed | calc-platform-desktop `origin.rs`: `::$DATA` and `:$DATA` stripped; only NotFound counts as absent, other read errors, non-UTF-8 and over-long streams fail closed to Unknown (Unblock); only `[ZoneTransfer]` is read and duplicate `ZoneId` refused. Native Win64 origin tests 3/3 (ww1, 2026-11-22). | UTF-16 streams fail closed rather than decode; other named streams not rejected: dc-dnusa |
| T2 | Fixed in code | `open_file` returns bytes, path and origin together; `GetDriveTypeW` remote detection for drive, `\?\` and `\.\` paths; DNA Calc startup and dialog opens and OneCalc's picker carry the origin; page opens are Unknown by design. | A real mapped SMB share: dc-2nn1 |
| T3 | Fixed | calc-host-vba enters the grant's policy; the host is wrapped in `PolicyHost` at construction. `a_guarded_grant_denies_native_com_under_an_ambient_full_policy` passed on Win64 (ww1). | Ambient thread-local still exists: dc-87f1t |
| P1 | Fixed | Only internally served `CreateObject`/app-object classes are exempt, by `is_host_class`; `GetObject` is always checked; the prefix API is gone. Tests `getobject_and_unregistered_prefix_classes_are_never_exempt`, `embedder_classes_pass_unlogged`. | Case-variant and end-to-end tests: dc-ucu6m |
| P2 | Partly fixed | `authorize_native_com` gates every catalogue and loader entry; triage denies; engine bind sites enter the compilation scope. | Policy comes from a thread-local scope, not a parameter; the standard-GUID skip against a forged reference is untested: dc-ucu6m |
| P3 | Fixed | `approval_matches` hashes the project, each module and the workbook bytes that `run_project` then executes; missing hashes never match. Test `full_approval_is_bound_to_route_project_and_executed_bytes`. | None |
| P4 | Fixed | Native dispatch on foreign objects is gated in calcvba-com typed slots and the Windows bridge. `a_foreign_native_object_cannot_dispatch_in_safe_on_either_backend` passed on Windows 2026-12-08. | None |
| P5 | Partly fixed | A denied case counts once as refused before comparison; an initialization denial refuses every case. Tests `a_swallowed_denial_is_one_refusal_even_when_the_value_matches_excel`, `a_swallowed_initialization_denial_cannot_produce_matched_cases`. | No reset or taint after a case's first denial: dc-vvf1g |
| P6 | Fixed for the cited cases | `VBA.Interaction.Shell`, `New`/`As New` and statement starts after `:` and `Then`/`Else`. Test `lexical_scan_tracks_qualified_builtins_new_and_statement_boundaries`. | `Interaction.Shell` without `VBA.`; conservative unresolved marking: dc-ucu6m |
| P7 | Fixed | Per-capability requested and denied counts kept apart from the 1,024 detail keys. Test `audit_saturation_retains_every_capability_and_denial`. | None |
| C1, C3, C4, C5, C6 | Fixed (dc-mndh) | Size checked before reading, shared memory budget, streamed JSONL; bounded formula scan; names and incomplete scans excluded from capture; `reader_build` on every record; repairs reported in classification and on open. | Host formula-cell budget still unset; an untouched source-preserving save keeps defective XML (no recorded decision): dc-40kmt |
| C2 | Fixed by refusal (dc-mndh) | Renaming or removing a chart precedent with a preserved chart or dialog sheet refuses the save; ordinary charts rewrite `c:f`. | Opaque part rewriting and edit-time retargeting: dc-1nbp.17 |
