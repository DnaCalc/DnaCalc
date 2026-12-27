# DNA Calc on the Mac: policy and plan

To build and run it on a Mac, step by step: [MAC_PLAN.md](../plan/MAC_PLAN.md). This page says what it should be, and why.

Status: agreed by the owner, 2026-12-10 (section 6). Work: epics dc-qoj5k (native code) and dc-17spk.23 (Mac).
It builds on [PORTABLE_EXECUTION.md](PORTABLE_EXECUTION.md) (hosts, verdicts, paths) and
[CODE_EXECUTION_POLICY.md](../architecture/CODE_EXECUTION_POLICY.md) (Off, Guarded, Unguarded).

## 1. The answer

**The goal: DNA Calc is compatible with Excel for Windows, on every platform.** It does not imitate Mac
Excel. An Excel for Mac flavour may come one day; it is not planned now.

This is also a selling point. Mac Excel cannot run much of what Windows workbooks contain. On a Mac, DNA
Calc can be a better match for a Windows workbook than Microsoft's own Excel.

"Like Mac Excel" and "the same everywhere" look opposed because two questions are mixed:

- **Dialect:** which Excel does this code think it is in? Today's answer is the same on every host:
  Windows (`#If Mac` is False, `\` paths, `C:\Users\...`).
- **Host:** what can this machine provide? This is the host profile, and it differs per platform.

A macro or add-in sees the dialect. Only the host layer knows it is on a Mac.

Why Windows Excel is the right thing to match on a Mac too:

- Workbooks come from Windows. Of 3,387 macro workbooks in our corpus, 36 were last saved by Mac Excel.
- What Mac Excel lacks is what Mac users complain about: no `Scripting.Dictionary`, no
  `FileSystemObject`, no ActiveX, no XLLs. Copying Mac Excel would mean refusing things DNA Calc can do.
- Two reference Excels would double the measuring. One set of answers holds for every platform.

## 2. The rules

1. **One behaviour.** Formulas, files, the object model and VBA give Excel for Windows' answers on every
   platform.
2. **Linux and Mac are one rule.** Code allowed on Linux is allowed on the Mac, at the same levels. A
   difference needs a technical reason, written down.
3. **A platform may refuse; it never answers differently.** Something the machine does not have gives
   the error Excel gives when that thing is not installed (429, 53, 68, 76).
4. **The Mac shows in the surroundings:** menu bar, Cmd keys, file dialogs, fonts, printing, where
   settings are kept.
5. **Apple's protections sit under ours.** Folder prompts and code signing apply as well as Guarded.
   They do not replace it, and Guarded is not weakened because they exist.
6. **No Mac flavour for now.** Code always sees Windows Excel. If a Mac dialect comes, it is chosen for a
   project, never guessed from the file or the machine.

## 3. What runs, at each level

The same table holds for Linux and the Mac.

| Code | Off | Guarded | Unguarded |
|---|---|---|---|
| VBA | held | runs; files only through the folders given to it; no programs or native libraries | runs with the person's own files, and `Declare` into native libraries |
| Office.js functions, in our process | not loaded | run, with time and memory limits | the same |
| Office.js panes, in a web view or the browser | not loaded | run in the web view's sandbox; calls into the workbook go through the policy | the same |
| Recompiled add-ins: C, Excel-DNA, xlOil with Python | not loaded | not loaded; native code cannot be contained | run in our process |
| Windows `.xll` and `.dll` files, registered COM add-ins | refused | refused | refused: they need Windows |

`Shell` keeps the rule of 2026-11-28 everywhere off Windows: refused, with a per-project list of allowed
commands.

## 4. Where Linux is now

Read from the code on 2026-12-10. "Reachable" means a person using the shipped program can do it.

| Code | Works in tests on Linux | Reachable in the Linux program | Missing for the Mac |
|---|---|---|---|
| VBA, three levels | yes | yes: `dnacalc run` and `dnacalc serve` | JIT on Apple silicon (the interpreter is the fallback) |
| Recompiled C add-ins | yes | **no** | loading on the Mac (`dl_iterate_phdr` does not exist there) |
| Excel-DNA, xlOil with Python | yes, in tests run by hand | **no** | the same, and a Mac build of each |
| Office.js functions | yes | **no, nor in any other program, Windows included** | nothing known |
| Office.js panes | host side and client library only | **no, nor in any other program** | the pane itself, on every platform |
| COM object model, in-process | yes, x86-64 only | no add-in uses it | ARM calling convention |
| A window | not built; the browser through `serve` | browser | the same browser route works first |

So the first gap is on Linux, not the Mac: VBA is the only add-in code a Linux user can run. Closing
that gap is most of the Mac work too.

Facts about ARM:

- **Numbers should match to the last bit.** Excel's x87 arithmetic is emulated in software on ARM, as it is in the
  browser. On an M3 they give the same bits as on Intel processors (2026-12-26). By default a Mac emulates Excel for Windows
  on Intel, and AMD can be chosen; Excel for Mac has other last digits: [MAC_PLAN.md](../plan/MAC_PLAN.md), section 4.
- **No code names ARM.** Nothing in either repository is written for `aarch64`.
- **A known trap.** The VBA JIT uses "the calling convention is System V" to mean "not Windows"
  (CalcVBA `calcvba-jit/src/native.rs`, three places). Apple silicon's convention is neither, so a Mac
  would take the Windows branch.

## 5. Plan

Each milestone ends on something observed. Milestone 1 is the work now; the rest waits for a Mac.

| | Milestone | Done when | Needs a Mac |
|---|---|---|---|
| 1 | **Linux runs what we allow** | In `dnacalc serve`, a person loads a recompiled C add-in, an Excel-DNA add-in and an Office.js function and gets their values in cells; opens a pane; and at Off and Guarded the native ones are refused with a message | no |
| 2 | **ARM is proven** | `calc-func`'s recorded Excel answers and CalcVBA's suite give the same bits on ARM Linux as on x86-64 (an emulated ARM machine is enough); the JIT traps above are fixed. CalcFunc's half is done (2026-12-24) | no |
| 3 | **A Mac runs `dnacalc`** | The runner and `serve` start on an Apple silicon Mac, and the corpus comparison gives the same cells as Linux | yes |
| 4 | **Add-ins on the Mac** | Milestone 1's list, on the Mac; the JIT runs | yes |
| 5 | **A Mac app** | A signed, notarised `.dmg` that installs on a clean Mac and opens a workbook | yes, and an Apple Developer ID |

Technical choices made here, unless the owner objects:

- **Apple silicon only.** macOS 27 does not install on Intel Macs.
- **The app allows add-ins in-process.** That needs two signing entitlements: `allow-jit` and
  `disable-library-validation` (third-party libraries).
- **CalcVBA's command line** turns `#If Mac` on when its Mac profile is chosen. Rule 6 makes that a
  project setting there too.
- **A native library keeps its Windows name in the workbook.** `Declare ... Lib "foo.dll"` looks for
  `foo.so` or `libfoo.so` on Linux and `.dylib` on the Mac, first in the folders the person configures
  and then beside the workbook, so a library someone puts next to the workbook cannot replace a
  configured one. One workbook then works everywhere. Windows files are never loaded (dc-5if8o).

## 6. The sandbox as an option

A sandbox is the operating system's own fence around a process: whatever the code inside tries, the system
refuses files, network or programs outside the fence. Guarded is our own fence, inside our process. A hole
in Guarded lets code out; the system's sandbox would still stop it.

| Form | What it gives | What it costs |
|---|---|---|
| **The App Store's:** the whole app, always on | a place in the store | the person must pick each file or folder a macro touches, and other people's add-ins may not load. This is what makes macros awkward in Mac Excel |
| **The whole `dnacalc` process, when asked** (`dnacalc run --sandbox`) | a safe way to run an unknown workbook, or many on a server | one setting for everything in that process |
| **A helper process for code** | Guarded backed by the system, and native add-ins contained for the first time | the app split into two processes, and slower calls between them |

Recommendation: yes as an option, in the second form first and on Linux, where the system offers it directly
(Landlock). The third form belongs with the surrogate question (dc-yn0th). Not the first. Bead dc-pf45b.

On the Mac the fence is fixed when a program is signed. It cannot be a switch in the app, so there the option
means a separate helper program. Apple advises giving the entitlement that loads other people's
libraries only to a program that needs it, which also points to a helper.

## 7. The owner's decisions, 2026-12-10

1. **Compatible with Excel for Windows, explicitly.** A Mac flavour perhaps someday, not initially.
2. **Unguarded may call native code on Linux and the Mac.** Designed, built and tested on Linux now
   (dc-qoj5k).
3. **Download, not the App Store.** The sandbox as an option is open (section 6).
4. **Mac work waits until we have a Mac.** The Linux work goes on and grows (dc-qoj5k, then Office.js), so that
   only the Mac-specific steps remain. ARM waits too.
