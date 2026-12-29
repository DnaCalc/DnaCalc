# Does cutting a formula to another sheet bring a name used inside a name?

**Answered · 2026-12-29 · Excel for Windows 16.0.20729**

Both cuts keep **26**. The [first recording](../../../../crates/calc-host/tests/fixtures/engine/cutnested-inner/excel.json) gives `#NAME?` for a new `=InitialCost` on Out, while the [second](../../../../crates/calc-host/tests/fixtures/engine/cutnested-both/excel.json) gives 13. The original [workbook](../../../../crates/calc-host/tests/fixtures/engine/cutnested-inner/book.xlsx) already stores `Sheet1!InitialCost*2` in `xl/workbook.xml`. Only the directly used names came along. Both moved totals change to 40 when the source changes to 20. The [answer](../../codex-answers.md#excel-questionscut-nestedmd) distinguishes a file that already contains an unqualified definition, which this recording does not test.

Start with a blank workbook with two sheets, Sheet1 and Out. Put 13 in Sheet1!A1. Create these names, both scoped to Sheet1. Keep the second definition unqualified and record the definition Excel actually stores.

| Name | Refers to |
|---|---|
| InitialCost | `=Sheet1!$A$1` |
| TotalCost | `=InitialCost*2` |

1. Enter `=TotalCost` in Sheet1!B2 and check that it gives 26.
2. Cut B2 and paste into Out!B2. Recalculate. Record the formula, its value and the scope and definition of each name on Out. Save, reopen and check again.
3. Repeat from a fresh workbook with `=TotalCost+0*InitialCost` in Sheet1!B2. The extra term is zero but names the indirect dependency.

**Prediction** — Excel keeps 26 in both versions, either by qualifying InitialCost in the transferred definition or by bringing both names across. If it brings only the directly mentioned names and keeps an unqualified reference, the first formula could legitimately lose InitialCost.

DNA Calc at `be34e9c12` gave 26 before both cuts. The first changed to `#NAME?`, the control stayed 26, and both results survived reopening. Also reproduced with `Ráte` and `_due` in place of InitialCost. I used HostSession with NameEdit scoped to Sheet1 and SkinIntent::Copy with cut set. The workbook fuzzer's setup rejects a sheet-qualified name here.

The recorded other-cutname cases cover direct use, qualification, shadowing and lookalikes. They do not settle this nested case. See `crates/calc-host/src/copy.rs:1694–1737` after `edf936c70` for the choice of names. This is not counted as a fault.
