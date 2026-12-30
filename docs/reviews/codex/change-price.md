# ChangeLink puts an order back on the old price list

**Open · 2026-12-30 · DNA Calc**

A macro switches an order from `old.xlsx` to `new.xlsx`. The amount changes from 34 to the expected 86, but the link already names the old file again. Changing the old price to 7 takes the order down to **14**. Saving and reopening the order keeps 14.

## The order in which the price lists open matters

1. Create and save `old.xlsx` with 17 in Sheet1!A1. Leave it open. Do the same for `new.xlsx` with 43.
2. In a third workbook enter `=[old.xlsx]Sheet1!A1*2` in A1. Call `orders.ChangeLink orders.LinkSources(1)(1), b.FullName, xlExcelLinks`, where `orders` is this workbook and `b` is `new.xlsx`.
3. Read A1 and the name returned by `LinkSources`. Change only the **old** price to 7. Read both again and rebuild.
4. Save `orders.xlsx`, close all three, then reopen just the order with link updates off and rebuild.

| Read | Old list opened first | New list opened first |
|---|---|---|
| Before ChangeLink | 34 | 34 |
| After ChangeLink | 86, **old.xlsx** | 86, new.xlsx |
| After editing old.xlsx | **14, old.xlsx** | 86, new.xlsx |
| After rebuilding | **14** | 86 |
| Reopened alone | **14, old.xlsx** | 86, new.xlsx |

**Expected: 86 from new.xlsx in either order.** Microsoft says [ChangeLink changes a link from one document to another](https://learn.microsoft.com/en-us/office/vba/api/excel.workbook.changelink). DNA Calc [follows changes in the open source](../../../docs/architecture/OBJECT_MODEL.md#10zl-links-to-other-workbooks-dc-z273c-26-dec-2026). The two price lists have different file names and neither moves. The [existing ChangeLink example](../../../crates/calc-host-vba/tests/fixtures/ordinary-macros/links.txt#L1-L6) uses closed sources.

Run the [case](cases/change-price.txt) from the DnaCalc root. For the control, exchange lines 3–4 with lines 5–6.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/macros.sh change-price target/review-change-price
```

Both the interpreter and JIT failed the final comparison and passed the control on a clean build of isolated master `1f58442364ba29018e67f290ee02708e8a335cf1`, Linux x86-64, Rust 1.94.1, automatic calculation, en-US, in-memory files. No random inputs or Excel run.

I also kept the new file's full path in a variable and closed one or both price lists just before ChangeLink. With **only old.xlsx open**, both engines saved 14 in either opening order. With the old list closed, the order stayed on new.xlsx at 86 through an unrelated edit and reopening, whether the new list was open or closed.

## A correct total can hide the wrong saved path

I repeated the comparison with both lists open through the workbook object model and Classic workbook sessions. Two orders buy two units from East and three from West. The old prices are 17 and 29, the new ones 43 and 53. I compared formula text and calculated number bits, then checked the worksheet XML, the prices in the external link, its `.rels` target and the result after reopening alone.

In **32 of 128 XLSX files** the saved relationship pointed back to `old.xlsx`. These were all the changed links where the old book opened first. Sixteen were ordinary saves and sixteen recovery copies. Saving and reopening the summary before changing the link made no difference. Reversing the order of the tabs made no difference either.

- In eight, changing the old East price to 7 saved **101 instead of 245**.
- In eight, changing the new East price to 71 saved **245 instead of 301**.
- In sixteen, with no edit or just a note, the saved prices and total of 245 were right despite the wrong path.

All 32 changes with the replacement book opened first and all 64 fresh links kept the right path and amounts. Unlike [exchanging sheet names](added-link-sheet.md), this needs no renames and already changes the source while both books are open.

**Hypothesis:** [ChangeLink with prices](../../../crates/calc-host/src/automation.rs#L2079-L2091) [replaces the path and values](../../../crates/calc-host/src/linked_books.rs#L490-L508) but leaves the previous source ID in `taken`. The [next object model call](../../../crates/calc-host/src/automation.rs#L2532) checks open workbooks. [The first match on either that ID or the new path wins](../../../crates/calc-host/src/linked_books.rs#L418-L440), in [workbook ID order](../../../crates/calc-host/src/runtime/exec.rs#L198-L215). The old ID can win and the code treats the old path as a Save As. Check changing one of several links and breaking a link too.

I found no matching report in either tracker or review. dc-q6ynq covers callable links and dc-z273c covers open workbook links generally.
