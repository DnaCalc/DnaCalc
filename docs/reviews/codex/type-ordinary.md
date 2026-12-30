# FORMULATEXT adds an @ before TYPE

**Open · 2026-12-30 · DNA Calc**

A formula audit reads `=@TYPE(VSTACK(B1,2))` where Excel recorded `=TYPE(VSTACK(B1,2))`. The result of TYPE is still 64. The length of the formula is **20 instead of 19**, and a check for the initial `=TYPE(` fails. This happens on opening the workbook, before clearing any inputs.

## Compare the recorded file and a two-formula control

1. Open a copy of [the recorded workbook](../../../crates/calc-host/tests/fixtures/engine/ms-histedit-stack-direct/book.xlsx). Grid!B1 is 1. L1 holds `TYPE(_xlfn.VSTACK(B1,2))` as an ordinary formula. Read `Range("L1").Formula2` and put `=FORMULATEXT(L1)` in M1. Both give the extra `@`. `Range("L1").Formula` has no `@`.
2. Put `=IF(LEFT(M1,6)="=TYPE(",37,0)` in N1. Rebuild, save an XLSX copy and reopen. It gives 0 instead of 37. I checked that the saved worksheet still has the original formula and 64 in L1, the extra character in M1 and 0 in N1. Re-entering the original text in the grid, Undo and Redo also left the extra character.
3. Run the [small comparison](cases/type-ordinary.txt) from the DnaCalc root with Bash, Rust and jq. It makes a new workbook with B1 = 1 and writes the same expression twice. After an XLSM save and reopen it calculates `LEN(FORMULATEXT(...))` for each cell.

```sh
bash docs/reviews/codex/cases/macros.sh type-ordinary
```

| Saved formula | Value | Formula2 after reopening | Length |
|---|---:|---|---:|
| L1 ordinary, written through Formula | 64 | `=@TYPE(VSTACK(B1,2))` | 20 |
| L2 array, written through Formula2 | 64 | `=TYPE(VSTACK(B1,2))` | 19 |

The [recording](../../../crates/calc-host/tests/fixtures/engine/ms-histedit-stack-direct/excel.json#L1-L7) gives 64 (`4050000000000000`) and the 19-character [Formula2](../../../crates/calc-host/tests/fixtures/engine/README.md#L161-L163) on opening **the ordinary formula** in Excel 16.0.20729.20116, en-ZA. L1 in the small file has the same `<f>` and `<v>` as the recording. L2 has the same expression with `t="array"`. [Microsoft specifies](https://support.microsoft.com/en-us/excel/functions/formulatext-function) that FORMULATEXT returns the formula bar text. The length and prefix tests are deductions from the recorded text, not additional Excel readings.

Both VBA engines gave the table and the two failed comparisons on clean isolated master `2bba8acff03a48263a7ccfde45d34d29d8ed648e`, Linux x86-64, Rust 1.94.1, default settings. No random inputs or live Excel. The [original scenario](../../../crates/calc-host/tests/fixtures/engine/ms-histedit-stack-direct/scenario.json) matched all 62 values but differed at L1 in all ten formula readings. `cargo xtask scenario --case ms-histedit-stack-direct` reproduces the text difference. The committed summary says zero text differences. The [comparison counts text separately](../../../crates/calc-host/tests/fixtures/engine/README.md#L169-L184).

## The input is an array but TYPE returns one number

**Hypothesis:** [formula display](../../../crates/calc-host/src/shown.rs#L22-L35) and [Formula2](../../../crates/calc-host/src/automation/formula.rs#L754-L777) both translate an ordinary formula. The [shape check](../../../crates/calc-fml/src/eval/legacy.rs#L627-L638) can treat a computed array like a range, putting an [intersection on the outside](../../../crates/calc-fml/src/eval/legacy.rs#L454-L459). Compare the [file decision](../../../crates/calc-fml/src/array_form.rs#L1078-L1109), which distinguishes a possible reference at TYPE. Check TYPE of other computed arrays alongside an actual range. The two [other](../../../crates/calc-host/tests/fixtures/engine/ms-histedit-stack/scenario.json) [stack cases](../../../crates/calc-host/tests/fixtures/engine/ms-histedit-stack-add/scenario.json) also gave ten extra `@` signs each. Count this once. No name changes (dc-v3ikr.50) or typed `@` (dc-1rq2b) are involved. I found no prior report of this TYPE case in either tracker or review index.
