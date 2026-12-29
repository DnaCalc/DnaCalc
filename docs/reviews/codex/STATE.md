# Independent review checkpoint

2026-12-29 09:33 UTC. Push access restored. Both codex/findings branches exist on GitHub. The independent review has begun. The next fetch is due around 10:02 UTC, the next report around 13:33 UTC if there is news, and a look back by 15:33 UTC if nothing is proven.

## Read-only sources

Leave CalcForms and CalcFunc-Evidence untouched. Keep tests, build outputs and reports outside both checkouts. Report proven CalcForms faults alongside DnaCalc findings in this folder on DnaCalc's codex/findings branch. Cite the exact CalcForms revision.

Use recorded Excel answers in CalcFunc-Evidence as proof. Cite the revision, path, row identifier, inputs, result cell, Excel build and relevant settings from the recording. Match the invocation, including omitted arguments, and preserve the recorded result bits or error. Exclude predictions, superseded observations and rows whose inputs Excel changed. Check for version or platform differences. Keep unanswered cases in excel-questions/.

## Where to resume

Both local branches are codex/findings. Never push master. Only tests, scripts, generators and reports belong on the findings branches. Leave production code alone. Keep this combined checkpoint in DnaCalc.

| Repository | Last fetched master | Last reviewed | Waiting |
|---|---|---|---:|
| DnaCalc | 110ab1915a64099423cdf6786a70dc7bfea50a75 | none | 847 |
| CalcVBA | c95f5e977e47ec21530ec2fbcb1a7b094c2be265 | none | 29 |

Run `. /workspace/.rust/activate` in each shell. Fetch both masters and merge them into their respective findings branches regularly. Rebuild the initial queue in each checkout with
`git rev-list --since-as-filter='2026-12-27T09:20:00Z' origin/master`.
Counts include merges. Keep the original cutoff. Fetch about every 30 minutes and give new commits priority.

The archive is at /workspace/CalcFunc-Evidence, revision dcc5527b10c4c90ce82ebd054b216094301f32ba. Verified the compressed and uncompressed sizes and SHA-256 against manifest.tsv for runs/w111-broad-20260929/answers/answers-abs.json. All 120 pinned ABS cases in DnaCalc match those input words and recorded answers. This establishes the source of those pins only.

## Evidence so far

Read both AGENTS files, the workbook fuzzer design and the baseline response. No earlier STATE or METHOD was available. Environment tests passed for formula acceptance (138 at 6daa09b2b), CalcVBA syntax and project containers (234) and CalcForms form files (5). Formula and VBA host WebAssembly checks passed. These checks establish build readiness only. No independent cases tried or findings claimed.

## Next

Start with the new packaging change and the table growth tests in DnaCalc, then inspect the CalcVBA changes to typed ByRef write-back, including early exits. Check existing engine fixtures before designing distinct scenarios. After the queue, compare incremental and full results, worker counts, history and valid file round trips, and compare valid VBA programs on VM3 and JIT. Avoid hostile input and vulnerability testing.

Shrink each discrepancy, retry on a clean build of current master, and check the tracker and previous reviews. Only recorded results or Microsoft documentation support Excel claims. Put predictions in excel-questions/. Keep one report per proven issue, with the exact command, expected and actual results, impact, revision, source lines, cause and related sites. Index reports by severity and state in README.md. Push each finding on codex/findings.

Update this file after each round. Update STATUS.md and append LOG.md every four hours with news and before stopping. Revisit methods daily and after six hours without a proven fault. Keep METHOD.md short and test changes against a planted error in a disposable copy only. Stop on user request or loss of build or push access.
