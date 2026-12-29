# Independent review checkpoint

Updated 2026-12-29 13:41 UTC. Continue until asked to stop or unable to build or push with no independent work left. Begin by reading AGENTS.md in DnaCalc and CalcVBA, DnaCalc's workbook fuzzer design and its 2026-12-25 baseline response. Read METHOD.md here.

Use only codex/findings in both repositories. No production edits. Only cases, scripts, generators and reports, all under docs/reviews/codex. Merge origin/master regularly. Fetch both roughly every 30 minutes, giving new commits priority. Push each finding with `git push origin HEAD:refs/heads/codex/findings`. Never push master. Use this file as the combined checkpoint after each round.

## Resume here

Both repositories fetched 2026-12-29 13:35 UTC. Fetch again by 14:05. Last report 13:33, next due 17:33 if there is news. Last [look back](METHOD.md) 13:31, next tomorrow or after six active testing hours without a finding since 13:38, whichever comes first. Thirteen proven and open, none repaired or rejected. [One waiting for Excel](excel-questions/cut-nested.md). See the [local index](README.md) and [CalcVBA index](https://github.com/DnaCalc/CalcVBA/blob/codex/findings/docs/reviews/codex/README.md).

- DNA Calc d62ca0311. [Whole-column reentry](whole-reentry.md) is a false alarm in the checker. Comparing two spellings and their saved books (method 2, 13:33–13:38) distinguished that from a wrong calculation. The shifts, What-if and desktop checks below produced no further finding by 13:41.
- DNA Calc d8235ca46. New [relative limit](entry-relative.md) and [formula](entry-formula.md) reports. The same rows checked separately give the right decision. Both failures reproduced again at 92e429c62. The [Undo](visibility.md) and [button](button.md) reports published after the previous checkpoint are included in the twelve.
- DNA Calc 0737b2069. Three new reports. A table resize silently omits a row from an imported sum with reversed endpoints. A mixed MathML and text expression shows the same term twice. The reference checker flags valid table growth. Use a file when ordinary entry would normalize away the interesting detail.
- DNA Calc 846a73c0e. A structured SUBTOTAL can switch columns when two names differ by spacing. SHEET(text) disagrees with the binder and the any-case host contract on accented names. Controls proved both on a fresh build. The ordinary workbook checks passed the two small cases despite both faults. Compare the user’s input with what is stored.
- CalcForms 3c6bba2. Changing one byte of a caption changed how the same VBA code decoded on reopen. Tested the exact DNA Calc dependency and a separate clean build with the target outside CalcForms. Byte equality alone missed it.
- CalcVBA c95f5e977. Both engines replaced the wrong collection in a ByRef call. A failed conversion let the JIT execute a later getter and sometimes change the error code. Use known items in unrelated slots and getters that count calls. A further 208 class argument combinations agreed.

### Next work

1. Give new commits priority. Next compare table and spill neighbours in d752ac135 and 4e786f5a9, then range edits and names in ddc3052ba. Check readers, formula text and independent expected values after Undo and Redo. Moving only a spill anchor was refused on loading in the last round, overlapping dc-v3ikr.53. Check the existing engine fixtures before generating cases.
2. The first 171 scenarios included 60 rejected data table edits. Reran those with the correct D1:E4 rectangle, plus patterns for sorting, displayed precision and names. All 114 corrected inputs ran. Another 36 name changes isolated differences on saving and reentering the @ prefix, overlapping open dc-v3ikr.68 and dc-hkebk. Do not count them as new faults. Trials with 480 results agreed with entry and forced calculation. Sixteen shared range scenarios gave 51,172 comparisons without a discrepancy.
3. Verified 83 compressed and raw answer files from CalcFunc-Evidence against manifest.tsv. Applied 521,741 distinct numeric argument and answer tuples from 13 functions to the library, excluding errors, unsupported rows and non-normal inputs other than zero. At least one of the Intel or AMD models matched each numeric result. Every direct answer obtained matched the general route for its own mode. This does not select a CPU for a recording of unknown provenance. Check recorded errors next and separate processor-specific cases. Check surviving reader formulas after sorting and filtering tables too.

On this Linux orb use `. "$HOME/.cargo/env"` for Rust 1.94.1. CalcVBA is a sibling checkout. PowerShell 7.6.9 is under `.amp/in/orb-backup/pwsh/opt/microsoft/powershell/7/` in DnaCalc. Recreate tools and sibling checkout if absent. The previous session's scratch directory is not available. Nothing in scratch is required for the published cases. Earlier checks passed 228 CalcVBA syntax and project unit tests, 5 CalcForms tests, the evidence harvest test, 534 calc-host tests filtered by round_trip and 36 calc-value WebAssembly tests in Node.

CalcVBA's `scripts/check.ps1` still stops at strict Clippy in unchanged parser.rs:2208 (nonminimal_bool) before the workspace tests. No checks disabled. The separate language-service run passed 12 unit and 175 integration tests with one ignored unit test. Windows COM and installer runs are unavailable here. Both review branches accept pushes. Amp cannot subscribe this personal thread to GitHub checks for either organization repository. No workflow dispatched.

## Review queue

Use `git rev-list --since-as-filter='2026-12-27T09:20:00Z' origin/master` in each checkout. Keep that cutoff and add later arrivals. Subtract only the completed groups below. The latest review named in the table is the most recent **work done**, not a claim that everything before that commit has been covered.

| Repository | Fetched master | Last examined | Reviewed | Waiting |
|---|---|---|---:|---:|
| DnaCalc | d62ca031181d3f7fbae861c8b097a7b96a909ed3 | 0a7b6b84b | 570 | 335 |
| CalcVBA | 9d679613e2e51de17180f1c883f80b47376a5f25 | 9d679613e | 37 | 0 |

## Work and proof

Build outside read-only repos. For a clean proof use an isolated worktree at current origin/master and a fresh CARGO_TARGET_DIR, record the SHA and verify no source diff outside the review directory. In CalcVBA run scripts/check.ps1 before commits and use the specified trailer. No fixes or relaxing checks.

After A, rotate B (same workbook, compare result bits, full and incremental, threads, undo and redo, save and reopen, host and library), C (valid VBA on VM3 and JIT, compare errors and effects as well as values) and D (valid file round trips for workbook, VBA and form fidelity). Keep work local to our code. Avoid hostile input and vulnerability testing. Do not repeat the Excel session's cases under crates/calc-host/tests/fixtures/engine.

Leave CalcForms and CalcFunc-Evidence read-only. Report any CalcForms faults here with the exact revision. In /workspace/CalcFunc-Evidence at dcc5527b10c4c90ce82ebd054b216094301f32ba, verify compressed and uncompressed hashes against manifest.tsv and cite the exact recording, inputs, cells, build and settings. Exclude predictions, withdrawn rows and changed inputs. The 120 ABS pins matched runs/w111-broad-20260929/answers/answers-abs.json exactly. Use recorded answers or Microsoft documentation for Excel claims. Put unconfirmed predictions and small cases in excel-questions/.

Shrink and try to refute each discrepancy. Check both trackers and docs/reviews. Reproduce on a clean build of current master. Write one file per finding with impact, command, result, expected result and why, revision, source lines, likely cause and similar sites. Index worst first in each README with open, repaired (commit) or rejected (why). Keep STATUS.md to one screen, overwrite every four hours with news, append one line with the same totals to LOG.md and push. Update both status and checkpoint before stopping.

Once a day and after six hours without a proven fault, spend at most 30 minutes looking back. Measure yield, check outcomes and missed repairs, plant a fault in an unpushed scratch copy, then change one or two things. Record why and a success test in METHOD.md under two pages, evaluating prior changes next time.

## Completed groups

### DnaCalc

297 two-parent merges have no independent edits under `git log --min-parents=2 --remerge-diff --format=@@%H --name-only` within the queue at this tip. These are mechanical checks. Both parents are separate work.

- 110ab1915, 1350f4304 — Equation fixture splits adjacent symbols into separate text runs. Compared drawing text with its parent and checked associated issue updates.
- 950e9814f — Traced nightly command and working directory through cargo xtask. No release or publish commands run.
- d55889b02 — Read arm64 COM build guard and window test exclusions. Windows execution unavailable on this host.
- eaf8e3623, 8dc2877da — Both callable functions and circular cells survived merging the trial changes. The evaluation reset now clears cell_reads too.
- 0b2128980 — Reviewed recording option parsing, wrapper and per-crate exclusion. A path with spaces may split in RUSTFLAGS, unverified on the full packaging route.
- 6daa09b2b, 742bcbf99, 70422d136, 16abda3c4, e74622e58, 53107f148, c1e244d4d, a73ab7f4c, 24f2b607b, c24380ae0, 83cb9197b, e1e5d8299, 3d10bd2c1, b8ac17c9c, bf070beb7, a1a217e7e, 39f4b060b, 401c7e134, ab9673457, 1de95b9b8, a38a98557, 283efb88e, 98e553445, 2df068c18, fb705440d, 79710fcd8, fb5ff05af, c058cddbe, 4b2e372e6, 2b01da5f5, 67b9d2b1b, c23925255, f47cd3506, c168f18cd, 6fb2729c5, 78287e146, b186fa3f1, b7a2c0a45, 8c7cca011, 7061a49b6, e28e99bdd, 23d838196, b5e963c1e, a6bee0806 — Verified the case identity, input hashes, recorded steps, retained book hashes and summary arithmetic against Excel captures. No replay of engine fixtures.
- e747f993f, f3aaeb67b, aa003f894, 2f6793390, e02d727f0 — Checked the recorded per-case counts against summary totals and formula count identities.
- 03e38071d — Spec review of proposed FastCalc survey, including branch-dependent obstacles. It describes future changes. Check active and inactive branches in trial APIs.
- 39116d151 — Read proposed user-function eligibility and per-call tracking. Test hidden reads, branch changes and error paths when available.
- bed299899 — Read the Notebook deletion choices and followed the one-step undo requirement into the companion sheet tests.
- e1461592e — Checked the What-if document write in the merged single undo step and updated UI selector. A failed settings write still falls back to showing the model, intentionally.
- a3858d0d1, 44958d6d7, a5f5c7b5f, 49eca78a5, 7a8ec9f30, da05f9a16, dc53f6317, 233bc3866, 9e817c40f, f4a597588, 336a49779, 6bac716fb, 99fe3c562, 47eb3c195, 9ef051f0f, e89dc1312, 026415350, c00fdd167, 55afed815, d590bc7c0, 92c34d8f9, c2fe7bfc5, bc1a9f352, a69de5d19, a2151c46e, 9f5cf7bb1, a82628842, 8f08fdecd, 441411056, 1f42024ae, 6232e37c4, 4f1c4403d, 9b864e039, b5f261ff4, 17b1491ac, 77c3bab6f, 4a595b437, 414f11eb1, 196bb99b8, d477fc081, 6b826b638, bfe87695f, 9cd8c2636, d386afb3e, 2fa7b80b7, 36b38a102, def6aefac, b3e4930d3, ddef5c2a4, 0f2344cf1 — Tracker-only. Inspected the changed issues, closures and remaining gaps. Verified all 68 changed IDs from the 51 patches still exist, changed dependencies resolve, and closures carry a reason. Code changes are separate work.
- 01a8172f6, d41ba7249 — Checked preparation of affected cells and formats in the changed tests. No production change.
- 0a800b6b3 — Tried 72 combinations of growth, shrinkage and spill blockers across edits, manual calculation and undo. The property checks found no difference.
- 434b2ac61, a2fb0aaa6 — Compared 480 trial results with actual entry and forced calculation for formula replacements, blanks, arrays, direct and indirect metadata, and subtotals. Results matched. Corrected data-table range from E2:E4 to D1:E4 before judging the scenario version.
- 3c1d320cd, 63b72687e — Checked the two routes for INDIRECT and macro name lookup. Twenty-four scenarios include Unicode names, chained names, changes and deletion. Differences in displayed @ marks on name changes overlap open dc-v3ikr.68 and dc-hkebk. No new value fault proved.
- 0a2ad337a, a59a50760, c35d1dbee, 887c6acf2, d3b015be8, 4607060ce, efe268965, 501c9ca39, 8f3defde6 — Compared all 45 external CalcForms and CalcVBA pins across the manifests with the corresponding resolved SHA in Cargo.lock. Each uses a single revision per source and there were no other file changes.
- b0009545f — Twelve sorts with mixed absolute and relative endpoints, reversed references, and either sheet edge. The clipped references stayed consistent across edits, history and reopening.
- 6c5ea93f3 — Eighteen number format changes with precision as displayed, automatic and manual calculation, percentages, scientific notation, two-section formats and scaling. No property discrepancy.
- 4c3f82c16 — Sixty accepted one-variable data tables with ordinary formulas, subtotals and spill inputs. Checked formula metadata, trial values and edit paths. Spill inputs returned a reference error as intended.
- 4589d22f9, 3ea7122ac, 4adc9ef4d — Reused 16, 17, 32 and 64 cell ranges with blanks, errors, text, repeated criteria, mixed signs, explicit refresh, manual calculation and multiple aggregate functions. Sixteen cases, 51,172 property comparisons, no mismatch or omission.
- 846a73c0e — Inspected the published build identifier, release timestamp and referenced commit in deployment metadata. Only published.json changed. No network deployment.
- 7335367b6 — 24 controls showed that a column name containing a space can make automatic totals point at the wrong column. See subtotal-space. Checked spill edits in automatic and manual modes too.
- d19b192fc, c6ce7efe0, 75cb9b810 — Checked mixed text and number specialization and the processor-specific route using archive witnesses. Compared direct answers with the general path in Fast, Intel and AMD modes. No path disagreement among the tested numeric inputs.
- 18f087de1 — Verified EXP and LN against 2,065 numeric records. Checked optimized numbers against the general path in each mode. Platform-dependent last bits require a matching processor before reporting any difference.
- 94e52bd52, a0f212ebb — Checked the updated picker geometry and reference selection over another dialog, alongside consistent CalcForms and CalcVBA pins. No live desktop or browser test.

- 0151e97bf, 69f050b08, 8e0fa3481, 44098621a — Two merge resolutions changed engine summary.json. Checked recorded hashes against available files at 940, 950, 957 and 966 cases. The filter-scope recordings include differences already counted by the authors. No live Excel run.
- d9fc419ea — Compared all 822 witness rows by field. Only calc_func_commit changed, in 509 rows.
- 16d6263d5, f8823f1f0 — Matched the five new tracker entries to the proposed exploratory calls, suspension, opt-out, slow functions and wizard detection. No runtime change.
- 328ebf102, 794af1fe2, cb94e38ce, 373a96144, b5f1ae451 — Reviewed Safari's relay, restarts every five groups, notebook alignment, screen setup and ARM test changes. The empty-text shortcut would also consume a single space, but Session::keys sends ordinary Safari keys by actions. Dropped this lead. No Apple or Windows run.
- 42a7b2fdf, 9c1a27998, 55eeaa2ca, 2190b8f4c, bbe1069bc, 278bb5e0b, 519e623ef — Traced the scheduling corrections, clock experiment, dependencies for values-only runs, runner choice and split browser and packed bundles. No workflow dispatched.
- ab95f5360, 2b0a7abec, 57d4f3f70 — Matched the single shard count to the restricted package matrix. Inspected PNG upload type and test window reset. All four question commands present in the two app files and two catalogues.
- 3231776f0, 11f68ccd2, 7f62e0062, ca25199fe, 7e174bd5c, f310e581c, ff7567481, 15894ade2 — Read the changes to platform instructions, add-in caveats, library version links and historical report pointers. No external installs or Excel claims.
- 9a04e5865, a5b60ad04, 5a0ccb2b7, 143e90e7b, 042fe7913, 24077806c, 87706dc7d — Mac measurement notes, corrected dates and processor choices. Checked the LN and TAN time conversions for 100,000 cells. No independent Mac measurements.

- 1b920be58 — Checked macro name cache identity through definition changes, provider replacement and disabling and enabling macros. set_user_functions clears the remembered definitions. No stale binding demonstrated.
- 5ae2b60fc, e5f8b4e36, 85c29a20c, 550cfc031, a82741418 — Inspected stale-value formatting with no previous value, fast mode, CRLF conversion, file paths, missing loop cache and dialog test substitutions. Test changes only. No Mac or Windows execution.
- fb6504536, 9ab3951e9, 004acb9d8, ba48884ad, 0e0a5f4aa, a7388b957, 07b1e6b1d, 0fa085818, 44dcad6a2, dd30a49d4, 3119fd4bd, becebf5f4, df2c97cd8, a5ba99e0f — Design history only. Traced trials versus entry, cell and array boundaries, repeated writes and Goal Seek through the successive proposals. Treat these as plans. Do not count the already documented macro fallback as a discovery.
- 019419f5a, 0737b2069 — Checked calc-clock-addin natively and verified the intended native-only compiler diagnostic for wasm32. Inspected the Safari runner selection and the macos-15 default. No hosted jobs started.
- fecebc435, 9c76f28ac — Two equations with a repeated separator duplicated a term in the page markup. Confirmed with a fraction and then three digits, with a minus sign as a control. See equation-repeat.
- 9cc752a94, eb6f1ae9c — Tested reversed ranges across growth, shrinkage, automatic and manual calculation, ordinary and legacy array formulas and cross-sheet references. Entering the formulas normalizes them and misses the imported-file error. Reproduced in the library, on open through HostSession and after Undo and Redo. See reverse-table.
- f49318601 — The change to EnterValues now hits an incorrect expectation in the fuzzer. Set and type both trigger it. Controls without a table, a row away and with explicit resize distinguish it. See growth-check. The 72 range cases yielded 52 clean checks and 20 with alerts. Manual unasked alerts on the same expansions need separate evidence. Do not count them as new faults.

- 3731353f5, 997393691, e5c474b79, 91ce2b6d7, 70e3effc9, 223ec37f8 — Followed row visibility, the arrows-only predicate and spill exceptions. 32 new cases mix hide/show and all-pass and partial filters, plain ranges, a colon joined to INDEX, spills, manual mode and history. 7,033 comparisons, 10 left out. No disagreement. Also 54 header replacement cases gave 9,810 comparisons with 21 left out and no discrepancy.
- 3ba1159ac, 31867af10, 70bfac18c — Tried 24 partial spill copy and transpose cases with fresh and stale inputs and 48 data-table cases with dependent readers, history and different modes. No property findings. Ten transposes explicitly refused as unsupported. Five of those also had no prior edit for Undo or Redo.
- 70d16787d, 26c673445, 9decaf414, 6da6476ea, 6647ed22b, 69cd12300 — Checked assembly version, serial build, VS 2022 condition and matching debug variable in patch and app. Parsed run.ps1 with PowerShell. No Windows run or external project build.
- b500a2810, 04f5a556e — Checked Workshop page and route, desktop clipboard reset, attached-window test exclusions, 64-bit condition and removal of the clock experiment. No external jobs run.
- af9982d5e — Compared rounds_once with a separate x87 reference using 64-bit significands. Of four million additions and four million products, 3,998,063 and 3,996,126 were accepted by the shortcut and all those bits matched. Fused and split product residuals agreed. Included sums just below halfway and exponents on both sides of 1.
- a78a7d02d, e54091923, d0b91e81b, f87399d03, 37c61b2b8, da02e8000, 282bbb23d, 54fcf9c37, 41e104a39, b8f482fac, 76628fde7 — Checked engine summary inputs at these revisions, including merge resolutions. All available scenario and book hashes matched. Six absent inputs at each revision excluded. The ten new volatile subtotal recordings already count 50 mismatches. No Excel comparison repeated.
- be34e9c12 — Varied the first embedded equation's print option in old-equations.xlsx through 0, false, 1, true. Two visible objects gave one or two printed pictures as specified. An unsupported object only blocked printing when selected for print.
- ed9bb00c9 — Checked the page and worker handshake, multi-part UTF-8 data crossing the 64 KiB boundary, normal channel fallback, observer cleanup and wheel guard. In Node, three shared messages and one ordinary one arrived intact, as did all four on a non-isolated page. No Firefox or native window run.
- 6b0900799, db741595c — Followed What-if and document lifecycle through creation, copying, distinct settings, switching and deletion, and Shift+F3 through idle and selection checks. A deferred write reads the current model when it runs. No demonstrated loss on switching.
- 39dfe661a, 6ebfcc924, b73dcb739, bcae41754, 67f25ac22, 3091cad35 — Reviewed comparison replacement order and time source, filtering of unanswered records, non-Windows test guards, program copy and Linux path recovery, and the four jobs covering all 12 shares. Replacement removes the old folder before rename, so a failed rename could still leave a gap. No actual failure seen.
- 30e6bf97d — Checked dc-zu9zr and dc-eunfv closure evidence, open dc-jpzps and dc-93szw. Followed the linked button reproducer to the public assignment path.
- edf936c70 — The fuzzer refused sheet-qualified names during setup. Redid 30 cross-sheet cuts directly in the host with sheet-scoped NameEdit. LET, LAMBDA, mixed qualification and non-ASCII references worked. A name referring to another local name lost the inner one after the cut in three cases. See excel-questions/cut-nested.md. The outcome may be intentional.
- 868361101, fb89c0ded — Rechecked the two published cases and neighbouring controls. Removing a name with a sheet hide still blocks Undo. A literal exclamation mark still changes the assigned macro. See visibility.md and button.md.
- f840780d4, f05ebf6d9, efbec3803 — Would a name, lambda or IFERROR hide an unsupported user function from a What-if trial? All six indirect OWN calls were refused, both pure controls gave 3. The random-state trial checks passed.
- 84e7365f1, a9a730e6d — Does App submission enforce the new row's own Stop rule? Two distinct failures, also when inserting above totals. See entry-relative.md and entry-formula.md. Fixed literal limits and valid boundary controls worked. The Note field followed its cell between A6 and A7 through Undo, Redo and save/reopen.
- 012b12d04, 2a411e54a — Compared two blocks and 11 commands with their lists. Checked menu smoke and Safari test setup for pages without a formula bar. No Safari run.
- b87dffc81, 5a12b5ef9, 95a42534b, c487777b0, 92e429c62 — Checked the installer plan, sequence tests, step timeout and the new SQL reader against its callers. The script parses in PowerShell, the SELECT is last and the 15-minute timeout leaves room for logs in a 30-minute job. No Windows trial here. Open unsaved work is not covered by the recorded trial.
- bb3d05dd7, d8235ca46 — Checked hashes, operations and totals for 27 AutoFilter cases, 252 states. The recordings already account for 677 matches and 176 differences out of 853. No new finding.
- 9b9a630af — The nightly merge chose toggling sheet tabs over adding a toolbar as the test edit. Read the Undo and bring-back assertions. Either starting setting changes when toggled. No shell run.
- 7a612348e — Does the newer installer trial cover work in progress? It edits H3 to 4711 and 8322 in two windows without saving. Read the workflow and controls and parsed all three PowerShell scripts. Windows run unavailable.
- a777cfb9d, 6b2a4bb15 — Checked hashes, operations and counts at the respective revisions. The four WEEKNUM recordings cover 30 states, 100 matches and 46 known refusals out of 146. Seven trialmeet and sortrefs cases cover 52 states and all 374 match. Followed number formats and displayed precision into the case runner. No live Excel run.
- ab3b2b0f5, 57a7d3919 — Do fixed endpoints change a whole line on copy or reopen? 48 cases with qualified and multiple ranges: 12,612 comparisons, 48 left out, 28 reentry alerts and no other failures. See whole-reentry.md for the reduced proof.
- 35f8927c6 — 56 automatic and manual shifts, fills, copies and transposes with fixed and dynamic arrays including text and errors. 23,757 comparisons, 56 left out and no failures. Checked 320 final numbers by bits and 102 stale source values separately.
- e0aa5518a, dc45000aa, d9ba5e0c9, 36f4f5474 — Checked argument handling and whether stopping a debug run leaves a recovery prompt. Six launcher and four journal tests passed. Parsed run.ps1 and checked hello.xlsx contains SayHello("Visual Studio") in A1. No Visual Studio or Windows run.
- 0a7b6b84b — What-if offered both endpoints of 99 and 100 cells, neither of 101. The three-step result came before each single sum and both results had the expected bits. The existing length, labels and scenarios tests passed through the port.

### CalcVBA

6 two-parent merges have no independent edits under `git log --min-parents=2 --remerge-diff --format=@@%H --name-only` within the queue at this tip. These are mechanical checks. Both parents are separate work.

- 9d68d05df — Ran six qualified forms of DoEvents in VM3 and JIT. All returned normally.
- 0bb4666df — Compared 180 array and record programs with fractional, text, invalid and variable subscripts, plus ByRef edits. Outputs agreed once process-specific record addresses were removed.
- 029f29723 — 128 generated append, error, mid-string and ByRef cases gave equal public results on both engines.
- 607f224f4 — 80 Select Case combinations of selector types and Variant values agreed on both engines. No Excel extrapolation.
- 2ddcbd8c3 — Traced nested If and label handling plus indexed property assignments. Both engines matched eight nested truth tables and 24 label examples. Get as a label was rejected by both, with no evidence it should be accepted.
- 41432b00d, 084e89c02 — Checked value shadowing and qualified member lookup across module chains and parent scopes.
- 104f7258c — Typed ByRef object copy-out. Sixteen object tests agreed on VM3 and JIT. A separate invariant caught both overwriting the wrong element, proven on c95f5e977 and filed as byref-array-index.
- 94c40fe89 — Dynamic and static object arguments, CallByName and default getters that count reads. VM3 and JIT disagreed on side effects and even Err.Number after a failed conversion. See member-arguments.
- e54f50dcb, 540fa7ef8 — Checked the numerical guard on x87 precision and the coroutine fallback by target. Control word is restored and Windows ARM uses no coroutine. No Windows runtime test.
- e74456955, 61cc8b299, e00e58cab — Reviewed test settings for conditional compilation vs host files, US date order and the no-argument COM fixture. No production change. Mac and Windows runs unavailable.
- d88344e70, 907064c00 — Reviewed client lifecycle changes for the local service and debugger. Read the partial handshake and shutdown tests. No Windows execution.
- 919200415 — Traced native library extension mapping and record return paths. The Linux tests cover mixed and floating records. No Apple runtime here.
- 4a9ad94b5 — Examined the new logarithm seed in Rate, keeping its two refinements. The lower bound on nonzero 1 + r rules out the suspected reciprocal overflow for tiny bases.
- bb3d774d2 — Checked continued public-only binding alongside the private document lookup, and the Case numeric conversion against the named exceptions in the fixture.
- 52421439c, 8097a9883, 3a9849632 — Compared 105 combinations of parentheses, receiver and declared type, plus WithEvents calls and empty-name CallByName on a project object and Nothing. Both engines agree. Checked window emulation dispatch and parameter counts by inspection.
- 82eac8194 — Reviewed the optimization job lifetime and the document interface identity rule. The two changed routes are platform dependent. Linux cannot validate Windows loader or COM behaviour.
- d1fd3476b, 771f3b244, 9d679613e — Can a local declaration hide a library member after the cache warms up? Eight successive edits including Range as Workbook then Worksheet gave the same completion lists and hover results as fresh workspaces. Each expected member appeared. Reviewed unqualified names, hidden members and the changing-library test.
- 5c6cd72e0, 3048545b1, 930c4972a, c211ac787, 06a1f68f6 — Do shared library answers depend on read order or eviction? Compared 72 embedded metadata requests through fresh, cached and shared reads with different aliases, locales, versions and types, limiting the cache to four. All agreed. The separate shared-constant test passed. The live library sibling test is Windows-only and selected zero on Linux.
