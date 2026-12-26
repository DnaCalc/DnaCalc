# Answers to the baseline review of 25 December 2026

The [review](../2026-12-25-baseline-review/README.md) read DnaCalc, CalcVBA and CalcForms without running them.
This folder answers each of its findings: whether it is true of the code, what was changed, in which commit, and which
test holds it. Each report of the second and third pass has a file of the same name here, with a heading for each finding.

The review counts 189 causes after merging. The files here answer the 307 separate findings of those two passes instead,
because the merged list leaves out details. Where findings have one cause, the later answer points to the first. The
register of critical causes in the fourth pass is made of the same findings: see [the table below](#the-critical-causes).

## Where it stands

| Answer | Critical | High | Medium | Low | All |
|---|---:|---:|---:|---:|---:|
| Repaired | 44 | 94 | 76 | 15 | 229 |
| Not a fault | 0 | 1 | 1 | 3 | 5 |
| True in part; that part is repaired | 5 | 23 | 22 | 8 | 58 |
| True; left as it is, with the reason | 2 | 4 | 3 | 6 | 15 |
| All | 51 | 122 | 102 | 32 | 307 |

Nothing waits for an answer. Most findings were true, and most of them had small repairs.

| Report | Findings |
|---|---:|
| [p2-01-calc-func-value](p2-01-calc-func-value.md) | 14 |
| [p2-02-calc-doc-xml-verdict](p2-02-calc-doc-xml-verdict.md) | 13 |
| [p2-03-fml-engine](p2-03-fml-engine.md) | 15 |
| [p2-04-ffi-com-host](p2-04-ffi-com-host.md) | 21 |
| [p2-05-xll-addin-surrogate](p2-05-xll-addin-surrogate.md) | 18 |
| [p2-06-host-vba-js](p2-06-host-vba-js.md) | 20 |
| [p2-07-desktop-platform-servers](p2-07-desktop-platform-servers.md) | 23 |
| [p2-08-skins-ui-rendering](p2-08-skins-ui-rendering.md) | 15 |
| [p2-09-calcvba-automation-runtime](p2-09-calcvba-automation-runtime.md) | 20 |
| [p2-10-calcvba-jit-abi-coroutines](p2-10-calcvba-jit-abi-coroutines.md) | 10 |
| [p2-11-calcvba-com-aot](p2-11-calcvba-com-aot.md) | 24 |
| [p2-12-calcvba-hal-engine-vm3](p2-12-calcvba-hal-engine-vm3.md) | 17 |
| [p2-13-calcvba-compiler-services](p2-13-calcvba-compiler-services.md) | 10 |
| [p2-14-calcforms-pal-runtime](p2-14-calcforms-pal-runtime.md) | 12 |
| [p2-15-calcforms-backends](p2-15-calcforms-backends.md) | 11 |
| [p2-16-tooling-deps-pins](p2-16-tooling-deps-pins.md) | 16 |
| [p3-a-core-calc-doc](p3-a-core-calc-doc.md) | 9 |
| [p3-b-host-ffi-com-xll](p3-b-host-ffi-com-xll.md) | 9 |
| [p3-c-calcvba-seams](p3-c-calcvba-seams.md) | 12 |
| [p3-d-vba-forms-crossrepo](p3-d-vba-forms-crossrepo.md) | 9 |
| [p3-e-apps-skin-webview](p3-e-apps-skin-webview.md) | 9 |

## Where the changes are

All of them are on `master` of the three repositories.

| Commit | What it holds |
|---|---|
| [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956) | Functions, files, engine, C and COM libraries, XLL and add-in hosts, macro security, desktop, servers, drawing |
| [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b9) | Confined runs, forms in served pages, new workbooks from a file, tools that talk to Excel |
| [DnaCalc fdb192345](https://github.com/DnaCalc/DnaCalc/commit/fdb192345299e68f04051fa6f9397d2d4110a3fe) | Excel's own limits for nested regular expressions, calls of values and replaced texts; the list of RTD values |
| [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd) | All repairs in CalcVBA but one |
| [CalcVBA 49047a072](https://github.com/DnaCalc/CalcVBA/commit/49047a072426b104409b833770d6d3cb35210d29) | A pointer in any place of a callback |
| [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e) | All repairs in CalcForms |

DnaCalc uses CalcVBA 49047a072 and [CalcForms 12aff1151](https://github.com/DnaCalc/CalcForms/commit/12aff115178f51f64a3913948f6fc6d8e9d8fed3),
which has the same CalcVBA.

## How a finding was checked

1. Read the code it names as it is today, and the code that calls it. The review is of an earlier commit.
2. Repair the cause. Where a test can show the fault without Windows or a second program, add one or extend one. The
   answer names it.
3. Where the finding is wrong, or right but not worth changing, say why.
4. Run the tests of all packages that changed.

What Excel answers decides what a formula may answer. A limit of ours that Excel does not have gives DNA Calc's typed
refusal, never an invented Excel error. Excel 16.0.20729 was asked about six limits, and the answers say where.

## What was not tried

- **Windows.** The Windows parts (WebView2, COM, XLL calls, task panes, the tools for Excel) were compiled for Windows
  and not run there. The findings there that need a real Excel add-in or a failing Windows call were answered by reading.
- **Mac.** The few Mac changes were neither compiled nor run.
- **Faults of aliasing.** The findings about Rust's rules for shared memory were repaired by reading. No run under Miri
  confirmed them, before or after.

## What stays as it is

These are the main points that are true and were left on purpose. Each answer gives the reason.

- A panic at the border of a C or COM function ends the program ([04-03](p2-04-ffi-com-host.md), [09-02](p2-09-calcvba-automation-runtime.md),
  [10-01](p2-10-calcvba-jit-abi-coroutines.md)). Rust defines that since version 1.81. The panics that the review found are gone.
- CalcVBA keeps a loaded program in memory until the process ends ([12-04](p2-12-calcvba-hal-engine-vm3.md)). It costs
  memory each time a project is loaded again. Bead dc-nm6sv holds it.
- After a trap in the browser, compiled VBA starts again in a new worker ([10-03](p2-10-calcvba-jit-abi-coroutines.md)).
- A regular expression of `VBScript.RegExp` can take as long as VBScript's own ([13-05](p2-13-calcvba-compiler-services.md)).

## The critical causes

The register in the [fourth pass](../2026-12-25-baseline-review/pass4-executive-synthesis.md) numbers them C-01 to C-35.
(The findings of `p3-c` carry the same letter: here they are written with their report.)

| Cause | Findings and their answers |
|---|---|
| C-01 | [04-02](p2-04-ffi-com-host.md): repaired, [06-01](p2-06-host-vba-js.md): true in part; that part is repaired, [06-02](p2-06-host-vba-js.md): repaired, [B-07](p3-b-host-ffi-com-xll.md): repaired |
| C-02 | [B-02](p3-b-host-ffi-com-xll.md): repaired |
| C-03 | [07-04](p2-07-desktop-platform-servers.md): repaired, [B-01](p3-b-host-ffi-com-xll.md): repaired |
| C-04 | [07-01](p2-07-desktop-platform-servers.md): repaired |
| C-05 | [07-03](p2-07-desktop-platform-servers.md): repaired, [16-06](p2-16-tooling-deps-pins.md): repaired |
| C-06 | [06-05](p2-06-host-vba-js.md): repaired, [13-01](p2-13-calcvba-compiler-services.md): repaired |
| C-07 | [12-03](p2-12-calcvba-hal-engine-vm3.md): repaired |
| C-08 | [04-01](p2-04-ffi-com-host.md): repaired |
| C-09 | [04-04](p2-04-ffi-com-host.md): repaired, [04-05](p2-04-ffi-com-host.md): repaired |
| C-10 | [04-03](p2-04-ffi-com-host.md): true in part; that part is repaired, [04-09](p2-04-ffi-com-host.md): true in part; that part is repaired, [05-01](p2-05-xll-addin-surrogate.md): repaired, [05-02](p2-05-xll-addin-surrogate.md): repaired |
| C-11 | [04-06](p2-04-ffi-com-host.md): repaired |
| C-12 | [04-07](p2-04-ffi-com-host.md): repaired, [04-08](p2-04-ffi-com-host.md): repaired |
| C-13 | [05-03](p2-05-xll-addin-surrogate.md): repaired |
| C-14 | [05-01](p2-05-xll-addin-surrogate.md): repaired, [05-02](p2-05-xll-addin-surrogate.md): repaired |
| C-15 | [07-02](p2-07-desktop-platform-servers.md): repaired |
| C-16 | [B-03](p3-b-host-ffi-com-xll.md): repaired |
| C-17 | [06-03](p2-06-host-vba-js.md): repaired, [06-04](p2-06-host-vba-js.md): repaired |
| C-18 | [03-01](p2-03-fml-engine.md): repaired |
| C-19 | [03-02](p2-03-fml-engine.md): repaired |
| C-20 | [A-01](p3-a-core-calc-doc.md): repaired |
| C-21 | [09-01](p2-09-calcvba-automation-runtime.md): repaired, [11-02](p2-11-calcvba-com-aot.md): repaired |
| C-22 | [09-02](p2-09-calcvba-automation-runtime.md): true in part; that part is repaired, [10-01](p2-10-calcvba-jit-abi-coroutines.md): true in part; that part is repaired, [11-11](p2-11-calcvba-com-aot.md): true in part; that part is repaired |
| C-23 | [09-03](p2-09-calcvba-automation-runtime.md): repaired |
| C-24 | [09-04](p2-09-calcvba-automation-runtime.md): repaired |
| C-25 | [09-05](p2-09-calcvba-automation-runtime.md): repaired |
| C-26 | [09-06](p2-09-calcvba-automation-runtime.md): repaired |
| C-27 | [10-02](p2-10-calcvba-jit-abi-coroutines.md): repaired, [10-03](p2-10-calcvba-jit-abi-coroutines.md): true; left as it is, with the reason |
| C-28 | [p3-c C-01](p3-c-calcvba-seams.md): repaired |
| C-29 | [11-01](p2-11-calcvba-com-aot.md): repaired |
| C-30 | [11-03](p2-11-calcvba-com-aot.md): repaired, [11-07](p2-11-calcvba-com-aot.md): repaired |
| C-31 | [11-04](p2-11-calcvba-com-aot.md): repaired |
| C-32 | [11-05](p2-11-calcvba-com-aot.md): repaired, [p3-c C-03](p3-c-calcvba-seams.md): repaired |
| C-33 | [11-06](p2-11-calcvba-com-aot.md): repaired |
| C-34 | [12-01](p2-12-calcvba-hal-engine-vm3.md): repaired, [12-02](p2-12-calcvba-hal-engine-vm3.md): repaired, [p3-c C-02](p3-c-calcvba-seams.md): repaired |
| C-35 | [12-04](p2-12-calcvba-hal-engine-vm3.md): true; left as it is, with the reason |

