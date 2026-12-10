# DNA Calc on the Mac: policy and plan

Status: proposal for the owner, 2026-12-10 (dc-17spk.23). Section 6 lists what is the owner's to decide.
It builds on [PORTABLE_EXECUTION.md](PORTABLE_EXECUTION.md) (hosts, verdicts, paths) and
[CODE_EXECUTION_POLICY.md](../architecture/CODE_EXECUTION_POLICY.md) (Off, Guarded, Unguarded).

## 1. The answer

**DNA Calc behaves the same on every platform, and what it matches is Excel for Windows.** It does not
imitate Mac Excel. Mac Excel's VBA behaviour is a setting on one project, off by default.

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
6. **The Mac dialect is chosen for a project,** never guessed from the file or the machine.

## 3. What runs, at each level

The same table holds for Linux and the Mac.

| Code | Off | Guarded | Unguarded |
|---|---|---|---|
| VBA | held | runs; files only through the folders given to it; no programs or native libraries | runs with the person's own files, and `Declare` into native libraries (new: question 2) |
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
  browser. Nothing has been run on ARM yet to prove it.
- **No code names ARM.** Nothing in either repository is written for `aarch64`.
- **A known trap.** The VBA JIT uses "the calling convention is System V" to mean "not Windows"
  (CalcVBA `calcvba-jit/src/native.rs`, three places). Apple silicon's convention is neither, so a Mac
  would take the Windows branch.

## 5. Plan

Each milestone ends on something observed. None is scheduled.

| | Milestone | Done when | Needs a Mac |
|---|---|---|---|
| 1 | **Linux runs what we allow** | In `dnacalc serve`, a person loads a recompiled C add-in, an Excel-DNA add-in and an Office.js function and gets their values in cells; opens a pane; and at Off and Guarded the native ones are refused with a message | no |
| 2 | **ARM is proven** | `calc-func`'s recorded Excel answers and CalcVBA's suite give the same bits on ARM Linux as on x86-64 (an emulated ARM machine is enough); the JIT traps above are fixed | no |
| 3 | **A Mac runs `dnacalc`** | The runner and `serve` start on an Apple silicon Mac, and the corpus comparison gives the same cells as Linux | yes |
| 4 | **Add-ins on the Mac** | Milestone 1's list, on the Mac; the JIT runs | yes |
| 5 | **A Mac app** | A signed, notarised `.dmg` that installs on a clean Mac and opens a workbook | yes, and an Apple Developer ID |
| 6 | **The Mac dialect** | Probes run in Mac Excel and in a project set to the Mac dialect agree | yes, with Excel |

Technical choices made here, unless the owner objects:

- **Apple silicon only.** macOS 27 does not install on Intel Macs.
- **The app allows add-ins in-process.** That needs two signing entitlements: `allow-jit` and
  `disable-library-validation` (third-party libraries).
- **CalcVBA's command line** turns `#If Mac` on when its Mac profile is chosen. Rule 6 makes that a
  project setting there too.

## 6. Questions for the owner

1. **Is Excel for Windows the model on every platform?** Section 1. *Recommended: yes.* Cost: a
   workbook written only for Mac Excel (Mac file paths, AppleScript) may need its project switched to
   the Mac dialect by hand.
2. **May Unguarded VBA call native libraries on the Mac and Linux?** On Windows, Unguarded VBA can call
   any DLL through `Declare`. The current table allows this on the Mac and refuses it on Linux, against
   rule 2. *Recommended: allow on both.* Unguarded already loads recompiled add-ins, which can do
   anything, so refusing protects nobody.
3. **Download only, not the App Store?** The App Store requires Apple's sandbox, which would not let
   third-party add-ins load. *Recommended: download only.* It needs Apple Developer Program membership.
4. **When do we get a Mac?** Milestones 1 and 2 need none. From milestone 3 a real Mac is needed, and Mac Excel
   on it for milestone 6. *Recommended: after milestone 2*, an Apple silicon Mac mini rather than a
   rented machine, because it also serves as the Mac Excel reference.
