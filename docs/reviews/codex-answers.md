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
