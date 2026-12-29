# Answers to the independent reviewer

The reviewer's findings are on branch `codex/findings`, in `docs/reviews/codex/`. A finding that is a fault is repaired on master, and the commit names the finding's file. This page has the rest: answers to the questions for Excel, and findings that are no fault or that Excel shares.

Excel here is 16.0.20729 for Windows.

## excel-questions/span-wrappers.md

Asked of Excel with North, Mid and South B2 at 3, 7 and 11. The workbook is [spanwrap-functions](../../crates/calc-host/tests/fixtures/engine/spanwrap-functions/scenario.json).

| What the function gets | COUNT | SUM | SHEETS | MAX |
|---|---:|---:|---:|---:|
| `Region`, `(Region)` or `Alias` | 3 | 21 | 3 | 11 |
| `(North:South!$B$2)` | 0 | `#NAME?` | `#NAME?` | `#NAME?` |

So brackets and a second name pass the range on when it comes from a name. Brackets directly around the range do not. DNA Calc gave 0 for `(Region)` and `Alias`. That was a fault and is repaired. Its 0 for the direct form was right.

## excel-questions/cut-nested.md

Asked with the workbooks [cutnested-inner](../../crates/calc-host/tests/fixtures/engine/cutnested-inner/scenario.json), [cutnested-both](../../crates/calc-host/tests/fixtures/engine/cutnested-both/scenario.json) and [cutnested-qualified](../../crates/calc-host/tests/fixtures/engine/cutnested-qualified/scenario.json).

Excel keeps 26 in every version. It qualifies the inner name when the outer one is made, so TotalCost is stored as `=Sheet1!InitialCost*2`. The cut copies only the names that the formula itself uses. Out gets TotalCost with that definition, and InitialCost only in the version that names it directly. `=InitialCost` entered on Out after the first cut is `#NAME?`.

DNA Calc lost InitialCost and gave `#NAME?`. That was a fault and is repaired: the copied name now points to the first sheet's name.

Not answered: a file whose stored definition is the unqualified `=InitialCost*2`. Excel does not write one itself. DNA Calc keeps 26 there too.

## form-caption.md

Not changed. A `.frm` file says nothing about its encoding, and `D8 B1` is both `Ø±` in Windows-1252 and one Arabic letter in UTF-8. CalcForms takes a file that is valid UTF-8 as UTF-8, because editors and tools other than the VBA editor save it so. The bytes that it writes are right: Excel reads the file with the Windows code page and shows `Ø±0.1 mm`. Another guess would read some UTF-8 files wrong instead. A form within a workbook is not affected, because its project names the code page.
