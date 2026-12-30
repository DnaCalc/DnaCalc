# Renaming a defined name leaves a drop-down writing through the old name

**Open · 2026-12-29 · DNA Calc**

The total and a Forms drop-down both use `Payment`. Rename it `StatusCode`. The total follows the change, but the drop-down does not. Give the old name to a different cell and choosing Paid **replaces that cell's formula with 2**. The file reopens with a total of **3 instead of 44**.

## Reproduce on one sheet

Run the [paired cases](cases/renamed-choice.txt) with Bash, Rust and jq from the DnaCalc root:

```sh
bash docs/reviews/codex/cases/macros.sh renamed-choice
```

1. On Data put 1 in A1 and `=6*7` in B1. Define `Payment` as `=Data!$A$1` and put `=Payment+B1` in C1.
2. Add a Forms drop-down with New and Paid, linked to `Payment`. Rename the workbook name with `ThisWorkbook.Names("Payment").Name = "StatusCode"`. Define a new `Payment` as `=Data!$B$1`.
3. Select Paid (`Value = 2`), rebuild, save a copy as XLSM, reopen and rebuild. In the control, set the link to `StatusCode` immediately after the rename instead of setting it before.

| When linked | A1 | B1 formula | C1 | C1 after reopening |
|---|---:|---|---:|---:|
| After renaming | 2 | `=6*7` | 44 | 44 |
| Before renaming | 1 | **Gone, now 2** | 3 | 3 |

**Expected:** both uses should follow the accepted rename. [Microsoft's Name Manager guide, “Edit a name”](https://support.microsoft.com/en-US/Excel/use-the-name-manager-in-excel) says, “If you modify a defined name or table name, all uses of that name in the workbook are also changed.” DNA Calc [already refuses a rename it cannot carry through a chart](../../../crates/calc-host/src/names.rs#L317-L331). A refusal before the change would also prevent the lost formula.

Both interpreter and JIT requests gave the table on clean isolated master `ad16559e5643925bab657f9d831cab684c4ffb35`, Linux x86-64, Rust 1.94.1, en-US, default calculation settings, no random inputs. Excel was unavailable. To inspect the failing file, set `DNACALC_ANSWERS` to an existing output directory and `DNACALC_SAVED` to `before.xlsm` for the command above.

## What persisted

In `xl/workbook.xml` the two names point to their intended cells. In `xl/worksheets/sheet1.xml` C1 has `StatusCode+B1` and the cached result 3. B1 has only `<v>2</v>`. Both `xl/drawings/vmlDrawing.vml` and `xl/ctrlProps/ctrlProp.xml` still link to `Payment`.

Reopening before the rename or between reuse and selection gave the same wrong write. Without reusing the name, Paid left A1 at 1. In separate checks a checkbox stopped updating its flag, and `ListFillRange` switched from New and Paid to 42 and Sold when the name was reused for a second range. Linking after the rename worked in all 18 controls per backend.

**Hypothesis:** the [name setter](../../../crates/calc-host/src/automation/navigation.rs#L724-L743) requests an identity-preserving change, but the [sources checked for rewriting](../../../crates/calc-engine/src/name_change.rs#L134-L142) omit Forms links and lists. The [link lookup](../../../crates/calc-host/src/sparklines.rs#L28-L35) and [list lookup](../../../crates/calc-host/src/sparklines.rs#L515-L523) resolve the surviving text. [Selection writes to the resolved cell](../../../crates/calc-host/src/sparklines.rs#L397-L413).

Unlike the [reused tab](reused-tab.md), this needs no sheet rename and affects controls already saved before the change. Neither [inserting a row](drop-link.md) nor [a digit in the name](drop-name.md) is involved. I found no matching defined-name case in the tracker or prior reviews.
