# Independent review checkpoint

2026-12-29 09:22 UTC. Stopped before the first review round. GitHub denied push checks for govert in both repositories (403). No reports reached GitHub. Wait for the owner to confirm access and request a retry.

## Where to resume

Both local branches are codex/findings. Neither existed remotely when checked. Never push master. Only tests, scripts, generators and reports belong on the findings branches. Leave production code alone. Keep this combined checkpoint in DnaCalc.

| Repository | Last fetched master | Last reviewed | Waiting |
|---|---|---|---:|
| DnaCalc | 0b2128980c0c2a8dd56810a5d72e6abab39d9f40 | none | 846 |
| CalcVBA | c95f5e977e47ec21530ec2fbcb1a7b094c2be265 | none | 29 |

Run `. /workspace/.rust/activate` in each shell. After access is confirmed, check for remote findings branches before pushing. Reconcile any intervening work. Fetch both masters and merge them into their respective findings branches regularly. Rebuild the initial queue in each checkout with
`git rev-list --since-as-filter='2026-12-27T09:20:00Z' origin/master`.
Counts include merges. Keep the original cutoff. Fetch about every 30 minutes and give new commits priority.

## Evidence so far

Read both AGENTS files, the workbook fuzzer design and the baseline response. No earlier STATE or METHOD was available. Environment tests passed for formula acceptance (138 at 6daa09b2b), CalcVBA syntax and project containers (234) and CalcForms form files (5). Formula and VBA host WebAssembly checks passed. These checks establish build readiness only. No independent cases tried or findings claimed.

## Next

Start with the new packaging change and the table growth tests in DnaCalc, then inspect the CalcVBA changes to typed ByRef write-back, including early exits. Check existing engine fixtures before designing distinct scenarios. After the queue, compare incremental and full results, worker counts, history and valid file round trips, and compare valid VBA programs on VM3 and JIT. Avoid hostile input and vulnerability testing.

Shrink each discrepancy, retry on a clean build of current master, and check the tracker and previous reviews. Only recorded results or Microsoft documentation support Excel claims. Put predictions in excel-questions/. Keep one report per proven issue, with the exact command, expected and actual results, impact, revision, source lines, cause and related sites. Index reports by severity and state in README.md. Push each finding on codex/findings.

Update this file after each round. Update STATUS.md and append LOG.md every four hours with news and before stopping. Revisit methods daily and after six hours without a proven fault. Keep METHOD.md short and test changes against a planted error in a disposable copy only. Stop on user request or loss of build or push access.
