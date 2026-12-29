# Re-entering the text of XLOOKUP selects another amount

**Open · 2026-12-29 · DNA Calc**

A lookup in row 2 returns the second amount, 13. Put the text that FORMULATEXT shows back into that cell. It now gives the first amount, **11**, and puts 13 in the row below. Both amounts survive saving and reopening. There was no change to the keys, the amounts or any reference.

## Two orders and three ways to select one

Put keys 2 and 3 in A1:A2 and amounts 11 and 13 in B1:B2. Use the properties in the first column to write these formulas. In row 4 read each with FORMULATEXT, then set the original cell's `Formula2` to that string. For example, F4 holds `=FORMULATEXT($F$2)` and the write is `Range("F2").Formula2 = Range("F4").Value2`.

| Entry | Text returned | Before | After | Reopened |
|---|---|---:|---:|---:|
| D2, Formula | `=XLOOKUP(A2,A1:A2,B1:B2)` | 13 | 13 | 13 |
| E2, Formula2 | `=XLOOKUP(@A1:A2,A1:A2,B1:B2)` | 13 | 13 | 13 |
| F2, Formula | `=XLOOKUP(A1:A2,A1:A2,B1:B2)` | 13 | 11 | 11 |

All three should keep 13 by the [re-entry rule](../../design/workbook-fuzzer.md#L47). The `@` in E2 makes explicit that only the key in the current row is wanted. F2 already takes that key before the write. With no write all three keep 13 on reopen. Directly **reading** `Formula2` on that last legacy lookup gives an explicit refusal under dc-17spk.12. The worksheet text and the host's displayed text give no such warning.

## Run the comparison

```sh
bash docs/reviews/codex/cases/macros.sh lookup-amount target/lookup-amount
```

The [case](cases/lookup-amount.txt) gives `13,13,13/13,13,11/13,13,11` in both the interpreter and JIT, failing the final check. Each uses its own in-memory XLSM workbook, automatic calculation, en-US and a full rebuild on reopen. Verified on isolated clean DNA Calc `8404e287515833b4d410d62b2ec9939b819c10b4`, Rust 1.94.1, Linux x86-64. No randomness or Excel run.

An independent [workbook scenario](../../../tools/workbook-cases/src/scenario.rs#L1641-L1658) with keys 2, 3, 5 and amounts 31, 37, 43 gave 37, then 31 and 37 in two cells. Undo restored 37 alone and Redo restored both. Unlike dc-v3ikr.60 and the copy, cut and delete cases in `tools/workbook-cases/found.jsonl`, neither range ever changes size. No matching earlier report found.

**Hypothesis:** [XLOOKUP's uncertain result shape](../../../crates/calc-fml/src/eval/legacy.rs#L630-L638) can prevent [the whole translation](../../../crates/calc-fml/src/eval/legacy.rs#L338-L346), including the `@` needed on the first argument. [FORMULATEXT](../../../crates/calc-fml/src/assist.rs#L41-L58) and the [formula bar](../../../crates/calc-host/src/shown.rs#L25-L35) fall back to the untranslated text. [Automation](../../../crates/calc-host/src/automation/formula.rs#L754-L777) can refuse instead. Check multi-column return ranges as well. Reviewed `87fab80e4` and `74d800aed`.
