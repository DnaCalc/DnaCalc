# The fuzzer rejects the recorded shorthand for a fixed whole column

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · review tooling**

On clean master `8404e2875` both spellings displayed `=ROWS($A:$A)`, calculated 1,048,576 and produced the same saved digest. All four reentry comparisons passed with none left out.

## Original failure

The workbook fuzzer reports a formula change on the first step of a passing Excel case. It stops the `reentry` check before it compares the result of actually typing the displayed formula again. The spreadsheet answer is correct.

## Reproduce

From the DnaCalc root with Bash, jq and Rust, run the [one-step reduction](cases/whole-reentry.sh). It takes the input and the displayed control from the existing recording, without changing the fixture.

```sh
bash docs/reviews/codex/cases/whole-reentry.sh
```

In an empty Grid sheet enter `=ROWS($A$1:$A$1048576)` in C3. In another empty copy enter `=ROWS($A:$A)`. Both show the latter formula, calculate 1,048,576 (`n:4130000000000000`) and save XLSX files with the same SHA-256. Neither spills. `reentry` passes the short form with two comparisons. On the long form it exits 1 after one comparison, none left out:

```text
Grid!C3 =ROWS($A:$A) is stored as =ROWS($A$1:$A$1048576), not =ROWS($A:$A)
```

**Expected:** accept this documented difference in spelling and continue checking the actual value and formula kind. Keep the stored ends. Excel 16.0.20729.20116 shows `=ROWS($A:$A)` in C3 at step 1 and in C4 after filling down at step 17 of [wholelines-entered](../../../crates/calc-host/tests/fixtures/engine/wholelines-entered/excel.json). The [engine summary](../../../crates/calc-host/tests/fixtures/engine/summary.json) gives 294 of 294 formula cells matched, no text differences. The [recorded rule](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L72) distinguishes storage from display. Relative ends can affect later copies. Both ends here are fixed.

## Controls and scope

Filling C3 down to C4 and then copying C4 to F8 gave identical displayed formulas, numeric bits and saved file hashes across the two workbooks. `=COLUMNS($A$1:$XFD$1)` and `=COLUMNS($1:$1)` gave the same false alarm on just the long form. A range ending one row early and one with just its last row fixed both passed. The separate `written` check passed all six copy cases.

Reproduced on a clean Linux x86-64 build of master `d62ca031181d3f7fbae861c8b097a7b96a909ed3`, Rust 1.94.1, automatic calculation, no generated inputs. Reviewed `ab3b2b0f5` and `57a7d3919`. Checked both trackers, earlier reports and `known.tsv`. The transposed paste and signed-zero cases in dc-ghbg8 concern other operations or inputs.

**Hypothesis:** `crates/calc-fml/src/assist.rs:24–32,45–55` deliberately shortens whole lines for display while `reference/written.rs:92–96` explains why their ends stay in memory. `tools/workbook-cases/src/fuzz/always.rs:244–277,309–316` compares those different storage strings literally. `fuzz/properties.rs:1991–2003` returns on that difference before the final re-entry at lines 2049–2079. The copy exception in `fuzz/texts.rs:498–525` does not apply here. Check formulas with several ranges without excusing changes to their other references.
