# A macro saves the last price it read through another workbook

**Open · 2026-12-30 · DNA Calc**

An order for three units costs **51 instead of 219** after a price change and a full rebuild. An equivalent formula beside it gives 219. Both amounts survive saving and reopening the order alone. Reading one cell in the intervening workbook, without writing anything, makes both orders correct.

## Two formulas for the same order

1. Create `sales.xlsx` with 17 in Sheet1!A1. In `prices.xlsx` put `=[sales.xlsx]Sheet1!A1` in Sheet1!A1. Save both and leave them open.
2. In a third workbook enter `=[prices.xlsx]Sheet1!A1*3` in A1 and `=[sales.xlsx]Sheet1!A1*3` in B1. Both give 51.
3. In the same macro, change the sale to 73, save `sales.xlsx` and call `Application.CalculateFullRebuild`. Read both orders. Save `orders.xlsx` and close all three workbooks.
4. Open just `orders.xlsx` with updates off and rebuild. Compare with a run in which the macro reads the price in `prices.xlsx` after the first rebuild, just before reading the orders.

| What the macro reads in prices.xlsx | A1 after rebuilding | A1 reopened | B1 both times |
|---|---:|---:|---:|
| Nothing after the change | **51** | **51** | 219 |
| The price after the change | 219 | 219 | 219 |
| The price at 29, before changing it again to 73 | **87** | **87** | 219 |
| Nothing during the same two edits | **51** | **51** | 219 |

**Expected: 219 in both cells.** The intermediate formula simply returns the open source's A1. DNA Calc [follows open workbooks](../../architecture/OBJECT_MODEL.md#10zl-links-to-other-workbooks-dc-z273c-26-dec-2026) and [rebuilds all open workbooks](../../../crates/calc-host/src/automation/mutation.rs#L1240-L1278). Neither the price nor the quantity depends on which cell the macro reads first. The same chain worked through Classic's workbook sessions. This comparison needs no assumption about Excel.

In the failing file `xl/worksheets/sheet1.xml` holds `[1]Sheet1!A1*3` with 51 and `[2]Sheet1!A1*3` with 219. The targets in `xl/externalLinks/_rels` are correct. The first link to `prices.xlsx` contains 17 and the second to `sales.xlsx` contains 73. Reading the intermediate price changes the first saved input to 73. Saving the order immediately after saving the source, without reading either total or requesting a rebuild, also saved 51 and 219.

## Run the comparison

Run the [case](cases/chain-price.txt) from the DnaCalc root. For the passing control, insert `f = price.Value2` immediately after `Application.CalculateFullRebuild` on line 12. For the last two rows, insert `source.Value2 = 29` just before line 11, with or without `: f = price.Value2` on that line.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/macros.sh chain-price target/review-chain-price
```

The interpreter and JIT both returned `51/51/51/219/51/219` instead of `51/51/219/219/219/219` on a clean build of isolated master `40ddd1ca17fc219d951dcbf101d683804d859e50`. Both passed the control. Linux x86-64, Rust 1.94.1, automatic calculation, en-US, in-memory XLSX files, no random inputs or Excel run.

**Hypothesis:** [before a macro call](../../../crates/calc-host/src/automation.rs#L2532), [follow_open_links](../../../crates/calc-host/src/automation/link_values.rs#L57-L72) checks the workbook being asked. [The order checks its immediate sources](../../../crates/calc-host/src/linked_books.rs#L376-L397). Rebuilding each book can leave the middle one using its previous input until a call there follows its own link. In contrast, [Classic checks the other open workbooks too](../../../crates/calc-skin-host/src/shown_workbook.rs#L394-L417). Check longer chains and two orders that share the same price list.

I found no matching case in either tracker or review. The [existing macro example](../../../crates/calc-host-vba/tests/fixtures/ordinary-macros/links.txt#L9-L12) links directly. The two-workbook cases dc-17fbn and dc-9420z involve a structural edit or Undo. Neither is needed here.

## Breaking the link freezes 51

Even an explicit update of the order leaves **51 instead of 219** as a fixed number. Insert these two lines after line 12 of the [same case](cases/chain-price.txt) and run the command above:

```vb
orders.UpdateLink prices.FullName, xlExcelLinks
orders.BreakLink prices.FullName, xlLinkTypeExcelLinks
```

Both engines gave the same six amounts as before on the same clean master. This time A1 in the saved worksheet contained only `<v>51</v>`, with no formula left to correct. B1 still calculated 219. Calling `prices.UpdateLink` or reading `price.Value2` just before the two lines fixed A1 at 219. [BreakLink should keep the value](../../architecture/OBJECT_MODEL.md#L547-L548) of three units at the current price of 73.

I added a second live order through `prices.xlsx`. After breaking the first link, reading the price gave 73 and both live formulas gave 219. Changing the price to 83 and saving the price list took both live orders to 249. The fixed amount stayed at 51, including after reopening. In 64 trials per engine, all 16 that skipped reading or updating the middle workbook froze 51. The other 48 froze 219. I varied which workbook received UpdateLink, the order of formula entry, a full rebuild and Save As versus Save Copy As.
