# Breaking an unrelated workbook link switches a table to last year's prices

**Open · 2026-12-30 · DNA Calc**

An order for three units shows **219** when saved. The saved formula now uses the 2025 price instead of the 2026 price. Reopening the file and rebuilding gives **51**. Neither price column changed places. The only link the macro broke was outside the table.

## Compare two ways of fixing E1 at 11

1. Save `other.xlsx` with 11 in Sheet1!A1. In a new workbook enter `=[other.xlsx]Sheet1!A1` in E1.
2. Make A1:C2 a table called `Rates` with headings `2025`, `2026` and `Amount`. Enter 17 and 29 in A2 and B2. In C2 enter `=Rates[@[2026]]*3`. It gives 87.
3. Call `orders.BreakLink source.FullName, xlLinkTypeExcelLinks`. For the control, replace that call with `q.Range("E1").Value2 = q.Range("E1").Value2`. Either way E1 becomes the number 11.
4. Change B2 to 73, rebuild, save `orders.xlsx` and close both workbooks. Reopen the order alone with updates off and rebuild.

| How E1 became 11 | C2 before saving | Formula saved in C2 | C2 after rebuilding |
|---|---:|---|---:|
| BreakLink | 219 | `Rates[[#This Row],[2025]]*3` | **51** |
| Assign its value | 219 | `Rates[[#This Row],[2026]]*3` | 219 |

**Expected: 219 both times.** Only E1 reads the other workbook. [BreakLink replaces formulas that use the link](../../architecture/OBJECT_MODEL.md#L547-L548). The [table round trip](../../../crates/calc-host/tests/round_trip.rs#L25051-L25088) checks that the stored reference to this row retains its column and value. C2 still needs B2, so the amount is 73 × 3. This comparison needs no assumption about Excel.

In the failing file `xl/worksheets/sheet1.xml` still holds 17 in A2, 73 in B2 and a cached 219 beside the changed C2 formula. `xl/tables/dnaTable.xml` still names the two years in order but its calculated column formula also says 2025. Saving and reopening before breaking the link gives the same wrong result. Using `=B2*3` or changing the heading and reference to `Y2026` keeps 219.

## Run the comparison

Run the [case](cases/table-year.txt) from the DnaCalc root. The runner checks both VBA engines. To inspect the file, set `DNACALC_ANSWERS` to an existing empty directory and `DNACALC_SAVED` to `orders.xlsx` before running it.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/macros.sh table-year target/review-table-year
```

Both the interpreter and JIT returned `87/True/219/False/11/51/True/11` instead of `87/True/219/False/11/219/True/11`. Both passed the value assignment control. Clean build of isolated master `40ddd1ca17fc219d951dcbf101d683804d859e50`, Linux x86-64, Rust 1.94.1, automatic calculation, en-US, in-memory XLSX files, no random inputs or Excel run.

**The formula can also disappear immediately.** Replace `2026` with `1` in the case. Breaking the first link removes C2's formula too, leaving 87 even after changing B2 and reopening. With a different workbook linked in D1 first, breaking the second link spared heading `1` and removed the formula for heading `2` instead.

**Hypothesis:** [the link scanner](../../../crates/calc-doc/src/book_settings.rs#L47-L77) treats the digits after the comma in `[[#This Row],[2026]]` as a workbook number. [BreakLink selects cells](../../../crates/calc-host/src/automation/book_settings.rs#L64-L77) and [replaces matching formulas with values](../../../crates/calc-host/src/automation/book_settings.rs#L328-L345). On save, [the same scanner reads the XML](../../../crates/calc-doc/src/save/book_settings.rs#L156-L169) and [larger numbers decrease by one](../../../crates/calc-doc/src/save/book_settings.rs#L107-L117).

I found no matching tracker or review case. The [scanner test](../../../crates/calc-doc/src/book_settings.rs#L110-L115) covers `Table1[2]` and `T[[2]]`. The [link test](../../../crates/calc-host/tests/automation.rs#L1925-L1959) checks renumbering a real second link. The [old path left in the file](broken-path.md) is separate: the wrong year also appears after reopening first.

## Equal prices hide the change until a new order

The [second example](cases/table-year.txt#L21-L44) starts both prices at 73. Define `ThisYear` as `=Rates[[#Data],[2026]]`. Put `=SUM(ThisYear)*3` in F1 and `=SUM(Rates[2026])*3` in G1. Both give 219 before saving and after reopening and rebuilding. Both formulas still look right.

Add a table row with 5 for 2025 and 41 for 2026. The new order should cost 41 × 3 = 123. Both totals should be 219 + 123 = 342. Save again, reopen and rebuild. The results below hold both immediately after entering the prices and after the second reopen.

| What changed in E1 | New row C3 | Named total F1 | Direct total G1 |
|---|---:|---:|---:|
| BreakLink | **15** | **234** | 342 |
| Assign its value | 123 | 342 | 342 |

The first save changed `ThisYear` in `xl/workbook.xml` to `Rates[[#Data],[2025]]`. The table's calculated column also changed to 2025, so the **new** row inherited the wrong year. Both changes survived the second save. Defining `ThisYear` as `=Rates[2026]` instead kept the named total at 342 but the new order still cost 15. The writer [scans both names and calculated columns](../../../crates/calc-doc/src/save/book_settings.rs#L33-L35).

The same command runs all three examples. Set `DNACALC_SAVED` to `equal.xlsx` for the first save of this example or `larger.xlsx` for the second. Both engines reproduced all three on clean isolated master `073564bf387cde6b0e2d772daeb3bdb480598a6e` with the settings above.

In 48 further comparisons on `40ddd1ca1` with unchanged product code, I varied the name's scope (workbook or sheet), equal and unequal prices, Save As and Save Copy As. Breaking either of two links changed all 32 new rows and all 16 names using `#Data`. The 16 shorter references kept the right column. Leaving both links alone worked in all 16 controls.

## Validation approves a payment above the limit

In the [third example](cases/table-year.txt#L45-L68), the 2025 limit is 73 and the 2026 limit is 17. Enter 40 in D3. Check `=D3<=SUM(Rates[2026])` in F1. Use `=D3<=SUM(Rates[[#Data],[2026]])` for both custom validation and a green fill on D3. Each reference covers the same single amount, 17. Only E1 uses the external workbook.

Break the link in E1, rebuild, save and reopen. A macro copies 40 to H1 if `Validation.Value` is true and writes zero otherwise. Save again and read H1 from the file.

| When | F1 | D3 valid | D3 green | Payment saved |
|---|---|---|---|---:|
| Before saving | False | False | No | |
| Reopened after BreakLink | False | **True** | **Yes** | **40** |
| Reopened after assigning E1 its value | False | False | No | 0 |

Set `DNACALC_SAVED` to `limits.xlsx` or `payment.xlsx`. In both copies `xl/worksheets/sheet1.xml` still says 2026 in F1 but **2025** in `formula1` and `formula`. The [writer scans both rule elements](../../../crates/calc-doc/src/save/book_settings.rs#L33-L35). Swapping 17 and 73 made the macro withhold a valid payment. Using `Rates[2026]` in just one rule kept that rule correct while the other changed.

Across 64 comparisons, the macro saved 40 instead of zero in eight files and zero instead of 40 in eight others. Eight more changed just the highlight. All 32 value-assignment controls worked. I varied each rule's spelling independently, reversed the limits, tried Save As and Save Copy As, and compared starting with `2026` against renaming `Current` and giving that old heading to a third column. The [existing rename test](../../../crates/calc-host/tests/round_trip.rs#L25452-L25493) and the link test above both passed.
