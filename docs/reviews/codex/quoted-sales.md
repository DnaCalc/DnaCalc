# A space in a sheet name drops both sales from a named total

**Open · 2026-12-29 · DNA Calc**

Rename Spare to East End. A count of two sales becomes **zero**. A total with `IFERROR` falls from **46 to 0**. Both wrong numbers survive a full rebuild, saving and reopening. The same sum written without the defined name stays at 46.

## Reproduce

Run the [three-sheet case](cases/quoted-sales.txt) with Bash, Rust and jq from the DnaCalc root:

```sh
bash docs/reviews/codex/cases/macros.sh quoted-sales
```

1. Use Data, Results and Spare in that order. Put 17 in Results!B2 and 29 in Spare!B2. Define the workbook name `Revenue` as `=Results:Spare!$B$2`.
2. Enter the three formulas below on Data. Rename Spare to East End and rebuild. Save a copy as XLSM, open it and rebuild again.

| Formula as entered | Before | After rename | Reopened |
|---|---:|---:|---:|
| `=COUNT(Revenue)` | 2 | 0 | 0 |
| `=IFERROR(SUM(Revenue),0)` | 46 | 0 | 0 |
| `=SUM(Results:Spare!$B$2)` | 46 | 46 | 46 |

**Expected:** 2, 46 and 46 throughout. The [project rule](../../../crates/calc-fml/src/eval/compile.rs#L2541-L2547) says that a named reference to one cell across sheets stands for that reference as a function argument. No sale or sheet position changed. The saved `xl/workbook.xml` defines `Revenue` as `'Results:East End'!$B$2`. Data!C1 sums exactly that reference. The file holds both original amounts and caches 0, 0 and 46 on Data.

Both VBA backends gave the table on clean isolated master `487f6c21b10b0bd94f058cc0533047cc2b9bef87`, Linux x86-64, Rust 1.94.1, automatic calculation, en-US, no random input. Excel was unavailable. Its recorded [named single-cell reference](../../../crates/calc-host/tests/fixtures/engine/creator-span-named/excel.json) and [quotes on renamed sheets](../../../crates/calc-host/tests/fixtures/engine/sheet-quotes/excel.json) cover the two controls separately.

**Excel also has a recording of the combination.** On build 16.0.20729.20116, [opening a quoted name](../../../crates/calc-host/tests/fixtures/engine/ms-inorder-opened/excel.json) gives 3 for `SUM(Parts)` and 2 for `SHEETS(Parts)`. The sum rises to 6 after an edit and stays 6 through removing and restoring the space. In [the spelling comparison](../../../crates/calc-host/tests/fixtures/engine/ms-inorder-rewrite/excel.json), steps 4–6 alternate `$A$1`, `$A$1:$A$1` and `$A$1` with the quotes unchanged. Excel keeps 11. Replaying on `402f727bf` gave `#REF!`, 11 and `#REF!`. These recordings cover the named sum, not the COUNT or IFERROR formulas above.

## What distinguishes the failure

Without VBA, `SUM(Revenue)` and `SHEETS(Revenue)` gave `#REF!` and `COUNT(Revenue)` gave 0. Undo restored all three. Redo brought back the errors. After reopening the XLSX, changing 29 to 37 raised the direct sum to 54 while the named total still showed 0 with `IFERROR`.

Of 64 host cases, all 48 with East End, O'Brien or R&D failed. All 16 with East worked. Varied the first or last sheet, the name at creation or after renaming, workbook or local scope and one or four workers. Writing `$B$2:$B$2` instead of `$B$2` in the definition worked in all 64, as did using the reference directly.

## Quotes alone are enough on import

Keep the tab names North and South. Editing the definition to add optional quotes left the host's stored text unquoted, so that comparison did not test the quoted form. Instead I wrote three XLSX files with XlsxWriter 3.3.7 and empty formula caches. The only difference under `xl/` was the definition in `workbook.xml`.

| Stored `Revenue` | COUNT | SUM | SHEETS | MAX |
|---|---:|---:|---:|---:|
| `North:South!$B$2` | 2 | 46 | 2 | 29 |
| `'North:South'!$B$2` | 0 | #REF! | #REF! | #REF! |
| `'North:South'!$B$2:$B$2` | 2 | 46 | 2 | 29 |

`(Revenue)`, `OtherName` defined as `=Revenue` and `(OtherName)` gave the same row as `Revenue`. The direct quoted reference always worked. Changing 29 to 37 raised the working sums to 54 and maxima to 37. The second row remained wrong, including after saving and reopening. The [recorded control](../../../crates/calc-host/tests/fixtures/engine/spanwrap-functions/excel.json) covers aliases and parentheses around names with unquoted tabs.

**Hypothesis:** `parse_formula` reports `QualifiedReferenceExpr` for `='Results:East End'!$B$2`. [Name handling](../../../crates/calc-fml/src/eval/compile.rs#L2590-L2601) checks for `SheetSpan3DReferenceExpr` (the unquoted form) or `RangeExpr` (the repeated address) before looking for a span. [Direct arguments](../../../crates/calc-fml/src/eval/compile.rs#L2617-L2625) can use the bound span immediately.

The [earlier repair](named-span.md) addressed two endpoints. Here the two-endpoint control works. The saved spelling is correct, unlike dc-tzorf, and neither tab resembles a cell address as in dc-0qa7k. The failure also occurs with the quoted name from the start, without any rename.
