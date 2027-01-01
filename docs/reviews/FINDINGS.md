# What became of every finding

[findings.tsv](findings.tsv) has one line for every fault that a reviewer, a fuzzer or a person reported and that needed
somebody to look at it (Govert, 31 December 2026). The reports themselves stay where they were written.
`cargo xtask findings` counts the lines by state and area and names those that don't hold.
`cargo xtask findings --area copy` shows one area, `--state open` one state.

| Column | What it holds |
|---|---|
| source | `reviewer`: `docs/reviews/codex/` on branch `codex/findings`. `calcvba-reviewer`: the same folder in CalcVBA. `function-fuzzer`: `docs/reviews/smart-fuzzer/` on branch `codex/smart-fuzzer-findings`. `engine-workbooks`: a group of the [engine workbooks](../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md), the middle word of their names. `codex-lanes`: a cause that groups reports of two further Codex runs: `docs/reviews/codex-page/` on branch `codex/findings-page` and `docs/reviews/codex-docs/` on branch `codex/findings-docs`. [findings-codex-lanes.tsv](findings-codex-lanes.tsv) gives the cause of each report. `pull-request`: a fault first described in a pull request, named `pr-` and its number. `review`: a fault that our own reviews of the repairs found; the cases of copying and links are in [copy-and-link-cases.txt](copy-and-link-cases.txt) |
| finding | The name of the report's file without `.md`, or of the group |
| area | One of the areas in `tools/xtask/src/findings.rs`. `testing` is for faults of our own test tools |
| state | See below |
| who | Who has it: a pull request as `PR 29`, or the thread |
| commit | The commit on master that repaired it |
| tests | The tests that keep it, with spaces between: the name of a Rust test, a file, or `file#name of the case`. `CalcVBA:file#name` is in the CalcVBA repository, where the check can't look; the commit is then the one here that moved to that CalcVBA. `soft_x87:` before a commit and a `file#text` means the soft_x87 repository |
| note | The reason for `no-fault`, `known` and `excel`, the other finding for `same`, and anything a reader needs |

| State | Meaning |
|---|---|
| `open` | Nobody has it |
| `taken` | Somebody works on it. Write the line before you start |
| `written` | A repair exists, but is not on master, or its test is not named yet |
| `repaired` | The commit is on master and the named test is there. Nothing else closes a fault |
| `no-fault` | Our answer is right, or Excel does the same. Evidence in [codex-answers.md](codex-answers.md) |
| `same` | Another finding covers it |
| `excel` | Excel has to be asked first |
| `known` | Excel's answer depends on chance or on what ran before. Ours stays steady, on purpose (Govert, 1 January 2027). The engine workbooks that differ for this are in [known-differences.tsv](../../crates/calc-host/tests/fixtures/engine/known-differences.tsv), and `cargo xtask findings` counts them apart |

- **One line for a cause**, not for a case. All cases stay as tests.
- Function results that differ from Excel have their own list, [RESULTS.md](../maintenance/RESULTS.md). Only what a person
  or a fuzzer wrote up as a finding is here.
- The branches `codex/findings` and `codex/smart-fuzzer-findings` belong to the reviewers. We don't commit there.
