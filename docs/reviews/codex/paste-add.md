# Paste Special with Add replaces 40 with 7

**Open · 2026-12-30 · DNA Calc**

Copy a fixed array formula worth 7 and add it to 40. DNA Calc accepts the paste and **saves 7 instead of 47**. In a mixed column, Add works on the ordinary formulas, so the first row can look right while the total is wrong.

## Reproduce with one cell

From the DnaCalc root, run the [macro and two controls](cases/paste-add.txt) with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh paste-add
```

1. Enter `=5+2` in B1 as an ordinary formula and in B2 as a one-cell fixed array (`FormulaArray`). Put 40 in C1:C3 and calculate.
2. Copy B1 to C1, then B2 to C2, each time using `PasteSpecial Operation:=xlPasteSpecialOperationAdd`. Copy B2 once more and choose Values with Add at C3.
3. Rebuild, save an XLSM copy, reopen and rebuild again.

| Source | Paste | Result | Saved formula or value |
|---|---|---:|---|
| B1 ordinary | All, Add | 47 | `=40+(5+2)` |
| B2 fixed array | All, Add | **7** | `=5+2` as an array |
| B2 fixed array | Values, Add | 47 | 47 |

Both VBA engines returned `40/47/7/47/7` instead of `40/47/47/47/47` on clean isolated master `b0b87f6fee8863899045c6f8ca93e550f4ccd158`, Linux x86-64, Rust 1.94.1, automatic calculation, en-US, no random input. The first number is C2 before the paste, the last is C2 after reopening. To inspect `xl/worksheets/sheet1.xml`, set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED` to `price.xlsm`. C2 has `<f t="array" ref="C2">5+2</f><v>7</v>`.

**Expected:** [Microsoft's Add example](https://learn.microsoft.com/en-us/office/vba/api/excel.range.pastespecial#example) adds each copied amount to the existing one. [The four operations](https://learn.microsoft.com/en-us/office/vba/api/excel.xlpastespecialoperation) all use the destination. If the combination is unsupported, refuse it before changing the workbook. No live Excel run or claim about how Excel stores a successful array paste.

## One paste both adds and replaces

In Classic, put 3 and 4 in H42:H43. Enter `=5+2` normally in I40 and as a fixed array in I41. Enter `=$H$42:$H$43` as a single fixed array in I42:I43. Copy I40:I43 and choose Paste Special, All, Add over 42, 49, 60 and 80 in J40:J43. The [Classic workbook request](../../../apps/dna-kit/src/paste_special.rs#L1069-L1081) gives **49, 7, 3, 4, totalling 63**. Adding gives 49, 56, 63, 84, totalling 252.

I exercised the workbook port without a browser. All 128 trials combining All or Formulas with Add, Subtract, Multiply or Divide lost the operation on the array rows. All 112 controls agreed: Values with any operation, or any of the three paste modes without arithmetic. Undo restored the original amounts. Redo, an unrelated edit, full calculation and reopening reproduced the discrepancy. Of 2,880 states, 1,152 differed. Made 976 same-format XLSX and XLSB saves, none refused. Used the `dc_5sr/features` twins, one and four workers, automatic and Manual after Calculate, Skip Blanks on and off. Checked the sources, destinations, total and next cell, including number bits and literal versus calculated.

An existing formula can disappear too. Change C2 to `=A1*2` with A1 at 20. The ordinary source gives the [documented project refusal for a formula destination](../../../crates/calc-host/tests/automation.rs#L14767-L14775), dc-oxh8w.43. The fixed array succeeds, replacing the formula with `=5+2`. Changing A1 to 23 and reopening still gives 7 on both engines.

**Hypothesis:** [copy writes the fixed array as one SetArray](../../../crates/calc-host/src/copy.rs#L2237-L2265). [Paste arithmetic](../../../crates/calc-host/src/paste.rs#L512-L567) reads destinations for Set and Clear only and skips the other edits. Both [VBA](../../../crates/calc-host/src/automation/clipboard.rs#L488-L507) and [Classic](../../../crates/calc-skin-host/src/batch.rs#L1651-L1669) use that step. Check partial array copies too. No matching report found in either tracker or the prior reviews.
