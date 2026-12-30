# Save As sends a named price back to the previous file

**Open · 2026-12-30 · DNA Calc**

An order has five units at the current price and five at the previous price. The current line goes from 155 to 355 as the price rises from 31 to 71. Save the price list under a new name and add the previous order from the old file. **Both lines now cost 155.** The total of 310 instead of 510 survives saving and reopening the order alone.

## Enter the same two references in opposite orders

1. Save `first.xlsx` with 31 in Sheet1!A1. Open it and create a separate order workbook.
2. In the order put `=[first.xlsx]Sheet1!A1` in E1 and define `UnitPrice` as `=[first.xlsx]Sheet1!$A$1`. Put `=UnitPrice*5` in A1. For the second order define the name **before** entering E1. Keep E1 in both.
3. Change the open price to 71. Check that A1 now gives 355. Save the price list as `later1.xlsx` or `later2.xlsx`, leaving it open. Reopen `first.xlsx` with the original 31.
4. In the order put `=[first.xlsx]Sheet1!A1*5` in B1 and `=A1+B1` in C1. Rebuild and save. Close all three files, reopen just the order with updates off and rebuild again.

| First entry | Current price E1 | Current line A1 | Previous line B1 | Total C1 | Reopened C1 |
|---|---:|---:|---:|---:|---:|
| E1 | 71 | 355 | 155 | 510 | 510 |
| UnitPrice | 71 | **155** | 155 | **310** | **310** |

**Expected: 510 in both orders.** DNA Calc [follows the open source](../../architecture/OBJECT_MODEL.md#10zl-links-to-other-workbooks-dc-z273c-26-dec-2026) and [updates its link when saved under a different name](../../../crates/calc-host/src/linked_books.rs#L417-L440). A1 and E1 already followed the price change together. Neither changes its formula. Only B1 was entered for the earlier file. Unlike [ChangeLink](change-price.md), both paths are right. Unlike the [hidden supplier](hidden-price.md), this needs no clearing of cells or call to LinkSources.

## Run both orders

Run the [paired case](cases/previous-price.txt) from the repository root. The two groups in each output line give A1 before and after the price edit, then E1, A1, B1 and C1 twice, before and after reopening.

```sh
out="$PWD/target/review-previous-price"
export DNACALC_ANSWERS="$out" DNACALC_SAVED=order2.xlsx
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/macros.sh previous-price "$out"
```

Both the interpreter and JIT failed the second comparison on clean isolated master `09ef964092a49686e6350d52587d5b7d400c2697`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation. No random inputs or Excel run. To inspect the control use `DNACALC_SAVED=order1.xlsx`.

In both XLSX files link 1 holds the current 71 and link 2 holds the previous 31. E1 uses `[1]`, B1 uses `[2]`, and A1 still says `UnitPrice*5`. The difference is in `xl/workbook.xml`: the control defines `UnitPrice` as `[1]Sheet1!$A$1`, the other as **`[first.xlsx]Sheet1!$A$1`**. I checked both paths and compared both prices and all four worksheet results bit for bit.

In 64 further trials on `f892b84e0` (unchanged product code), all 32 direct-first controls worked. All 32 name-first files kept the old file name. In eight, equal prices concealed it. In the other **24**, both engines charged the previous price twice. Editing only the previous price from 31 to 13 when the current price was still 31 gave 130 instead of 220. Workbook and sheet names, price edits before and after Save As, and ordinary and recovery copies showed the same problem. Four existing link tests passed, including the [direct reference to a newly saved source](../../../crates/calc-host-vba/tests/fixtures/ordinary-macros/links.txt#L21-L22). I found no matching report in either tracker or review.

**Hypothesis:** [name entry](../../../crates/calc-host/src/names.rs#L162-L165) can [substitute a link number only for a file already known](../../../crates/calc-fml/src/array_form.rs#L520-L525). Save As changes the target of that number, but the earlier name still contains the old spelling. The [sheet reader](../../../crates/calc-engine/src/read.rs#L890-L901) can then [find the old file by name](../../../crates/calc-doc-model/src/definitions.rs#L1225-L1237) when B1 gives it a link of its own. Check other formulas entered before the first direct link, including names used in validation.
