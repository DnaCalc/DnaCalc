# LinkSources hides a price that still updates the order

**Open · 2026-12-30 · DNA Calc**

A macro copies an order total to the approved amount only if the workbook has no external links. `LinkSources(1)` returns `Empty`, so the macro approves **155**. Changing the price in the other workbook then changes the order to **365**. The saved order keeps both amounts. Reopening it brings the link back to the list, too late for that check.

## Change only which reference comes first

1. Open `prices.xlsx` with 31 in Sheet1!A1. In a new order define `NextPrice` as `=[prices.xlsx]Sheet1!$A$1`. Enter `=[prices.xlsx]Sheet1!A1` in E1. For the control enter E1 before defining the name.
2. Enter `=NextPrice*5` in A1. Clear E1 and rebuild. Both orders now use the price through the name alone. Put zero in B1. If `IsEmpty(orders.LinkSources(1))`, copy A1's value into B1.
3. Change the supplier price to 73. Rebuild, save the order, close both workbooks and reopen the order alone with updates off. Rebuild again.

| First entry | A1 before the edit | Link listed after clearing E1 | Reopened A1 | Reopened B1 | Link listed on reopening |
|---|---:|---|---:|---:|---|
| Direct reference | 155 | Yes | 365 | 0 | Yes |
| Name | 155 | **No** | 365 | **155** | Yes |

**Expected: the link stays listed and B1 stays zero in both orders.** Microsoft documents [Empty for a workbook with no links](https://learn.microsoft.com/en-us/office/vba/api/excel.workbook.linksources). This order still follows the supplier. The tracker notes that defining a name alone does not create a link (dc-z273c). Here E1 already created it. In a separate run `LinkSources(1)(1)` ended in `prices.xlsx` before clearing E1 and after reopening. Neither order calls BreakLink. Unlike the [missing named price](named-price.md), the order has the price and calculates correctly.

## Reproduce both orders

Run the [paired case](cases/hidden-price.txt) from the repository root. The first pass is the control. The test checks the two totals, the amount copied and whether the link list is empty before and after saving.

```sh
out="$PWD/target/review-hidden-price"
export DNACALC_ANSWERS="$out" DNACALC_SAVED=order2.xlsx
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/macros.sh hidden-price "$out"
```

On clean isolated master `f892b84e054faeac5a4a4eb4696c398e02beb184` the assertion failed on both the interpreter and JIT with the two rows above. Linux x86-64, Rust 1.94.1, en-US, automatic calculation. No random inputs or Excel run. `order2.xlsx` is the failing order. Set `DNACALC_SAVED=order1.xlsx` for the control.

Both files link to `prices.xlsx` and store 73 in the external link and 365 beside `NextPrice*5`. I checked the numbers by bits. The control stores `[1]Sheet1!$A$1` in the name and zero in B1. The other stores `[prices.xlsx]Sheet1!$A$1` and 155.

In 64 further orders on 073564bf3 (same product code), **eight approved 155**. All eight defined the name first, cleared E1 and checked before reopening. Four then changed the price and four only added a note. Workbook and sheet names, Save As and Save Copy As behaved alike. Keeping E1, entering it first or reopening before the check left zero in all 56 controls. The [saved path test](../../../crates/calc-host/tests/automation.rs#L1793-L1818) and [existing link macros](../../../crates/calc-host-vba/tests/fixtures/ordinary-macros/links.txt) passed. I found no report of a live link disappearing from the list in either tracker or review.

**Hypothesis:** [Names.Add](../../../crates/calc-host/src/automation/structure.rs#L816-L828) can store the file name before there is a link number. [The test for remaining uses](../../../crates/calc-host/src/automation/book_settings.rs#L49-L62) looks for a [number in brackets](../../../crates/calc-doc/src/book_settings.rs#L47-L77). When E1 goes away, [the filter for newly made links](../../../crates/calc-host/src/automation/book_settings.rs#L299-L305) may therefore [omit the supplier](../../../crates/calc-host/src/automation.rs#L2043-L2067). Check other callers that decide whether a link is in use, including rules and charts.
