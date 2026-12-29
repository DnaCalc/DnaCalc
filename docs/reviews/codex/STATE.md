# Independent review checkpoint

Updated 2026-12-29 10:10 UTC. Continue until asked to stop or this machine cannot build or push. Begin by reading AGENTS.md in DnaCalc and CalcVBA, DnaCalc's workbook fuzzer design and its 2026-12-25 baseline response. Read METHOD.md here if present.

Use only codex/findings in both repositories. No production edits. Only cases, scripts, generators and reports, all under docs/reviews/codex. Merge origin/master regularly. Fetch both roughly every 30 minutes, giving new commits priority. Push each finding with `git push origin HEAD:refs/heads/codex/findings`. Never push master. Use this file as the combined checkpoint after each round.

## Resume here

Both repositories fetched 2026-12-29 10:08 UTC. Fetch again by 10:38. First regular report due 13:33, next look back by 15:52 if there is no further finding. No METHOD.md at startup. The [CalcVBA index](https://github.com/DnaCalc/CalcVBA/blob/codex/findings/docs/reviews/codex/README.md) has two proven, open issues. No Excel questions filed.

1. Continue A with the batch and worksheet changes in 868361101. Check named formulas and readers after delete, hide, undo and redo. Finish the substantive merges as well as the non-merge queue. On CalcVBA all commits in the first window have an initial review, with platform restrictions below. Go back for any new commits.
2. Two DnaCalc leads need a clean confirmation on 3665567fc. With a Sales table at A1:B2, headers Net Pay and NetPay, A2=1 and B2=2, type =SUBTOTAL(109,Sales[NetPay]) in A3. It appears to retarget column A. Compare with +0. Also compare SHEET("MÄRZ") with SHEET('MÄRZ'!A1) for the sheet März. Check the any-case contract on SheetHost and earlier reports. These are pending, excluded from totals. Use workbook-fuzz values with explicit JSON paths, --count 0 and --out. Then finish 171 generated cases on spills, tables, names and data tables and check any discrepancy against tools/workbook-cases/known.tsv.
3. Test the new equation handling on valid save and reopen. In later VBA work, check the exact slot updated in addition to comparing engines. Count side effects using getters. Ignore process addresses, check public record fields. A further 208 class argument combinations agreed. Distinguish compile-time type mismatches from runtime differences.

On this machine /workspace/scratch holds queues, ledger.py, update_state.py, scenarios.py and build logs. They are optional. The clean workbook build for 3665567fc uses CARGO_PROFILE_DEV_DEBUG=0 and cargo --config 'profile.dev.package."*".opt-level=0' build --locked -p workbook-cases --bin workbook-fuzz. Check scratch/clean-3665567fc.log, scratch/properties.log and scratch/vba-workspace-tests.log.

Environment checks passed on 138 formula acceptance tests, 234 VBA syntax and project tests and five CalcForms file tests, plus two WebAssembly builds. CalcVBA's strict Clippy check fails on unchanged source at parser.rs:2208 with Rust 1.94.1 or call.rs:3212 with stable 1.101.0. Both native CLI builds worked. The workspace tests were started separately.

## Review queue

Use `git rev-list --since-as-filter='2026-12-27T09:20:00Z' origin/master` in each checkout. Keep that cutoff and add later arrivals. Subtract only the completed groups below. The latest review named in the table is the most recent **work done**, not a claim that everything before that commit has been covered.

| Repository | Fetched master | Last examined | Reviewed | Waiting |
|---|---|---|---:|---:|
| DnaCalc | 3665567fc10210c4fbb936b1c5a04788c15b2bd2 | e1461592e | 343 | 512 |
| CalcVBA | c95f5e977e47ec21530ec2fbcb1a7b094c2be265 | 82eac8194 | 29 | 0 |

## Work and proof

Source the local tools with `. /workspace/.rust/activate`. Build outside read-only repos. For a clean proof use a fresh CARGO_TARGET_DIR, record the current origin/master SHA and verify no source diff outside the review directory. In CalcVBA run scripts/check.ps1 before commits and use the specified trailer. No fixes or relaxing checks.

After A, rotate B (same workbook, compare result bits, full and incremental, threads, undo and redo, save and reopen, host and library), C (valid VBA on VM3 and JIT, compare errors and effects as well as values) and D (valid file round trips for workbook, VBA and form fidelity). Keep work local to our code. Avoid hostile input and vulnerability testing. Do not repeat the Excel session's cases under crates/calc-host/tests/fixtures/engine.

Leave CalcForms and CalcFunc-Evidence read-only. Report any CalcForms faults here with the exact revision. In /workspace/CalcFunc-Evidence at dcc5527b10c4c90ce82ebd054b216094301f32ba, verify compressed and uncompressed hashes against manifest.tsv and cite the exact recording, inputs, cells, build and settings. Exclude predictions, withdrawn rows and changed inputs. The 120 ABS pins matched runs/w111-broad-20260929/answers/answers-abs.json exactly. Use recorded answers or Microsoft documentation for Excel claims. Put unconfirmed predictions and small cases in excel-questions/.

Shrink and try to refute each discrepancy. Check both trackers and docs/reviews. Reproduce on a clean build of current master. Write one file per finding with impact, command, result, expected result and why, revision, source lines, likely cause and similar sites. Index worst first in each README with open, repaired (commit) or rejected (why). Keep STATUS.md to one screen, overwrite every four hours with news, append one line with the same totals to LOG.md and push. Update both status and checkpoint before stopping.

Once a day and after six hours without a proven fault, spend at most 30 minutes looking back. Measure yield, check outcomes and missed repairs, plant a fault in an unpushed scratch copy, then change one or two things. Record why and a success test in METHOD.md under two pages, evaluating prior changes next time.

## Completed groups

### DnaCalc

283 two-parent merges have no independent edits under `git log --min-parents=2 --remerge-diff --format=@@%H --name-only` within the queue at this tip. These are mechanical checks. Both parents are separate work.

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
