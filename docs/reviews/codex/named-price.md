# A comment on a price name changes a reopened order from 129 to 0

**Open · 2026-12-30 · DNA Calc**

Define `CurrentPrice` in the order workbook to read 43 from the open price list. Add the comment `Per unit` when creating the name. **The first XLSX omits 43.** Open the order without the price list and recalculate: three units cost 0. Without the comment the same order costs 129. Entering the second link first also loses 43, even without a comment.

## Change only the comment or the order of entry

1. In `sales.xlsx` put 43 in Sheet1!A1 and 53 in West!A1. Keep it open.
2. In a new `summary.xlsx` define the workbook name `CurrentPrice` as `=[sales.xlsx]Sheet1!$A$1`. Enter `=CurrentPrice*3` in A1 and `=[sales.xlsx]West!A1+1` in B1.
3. Rebuild, save the summary once and close both workbooks. Open the summary alone and rebuild. Start again for each row below.

| First entry | Comment on CurrentPrice | A1 | B1 |
|---|---|---:|---:|
| Name | None | 129 | 54 |
| Name | Per unit | **0** | 54 |
| B1 | None | **0** | 54 |

**Expected: 129 and 54 in all three files.** The name belongs to the summary and refers to a cell, not to a name in another workbook. [DNA Calc's link rule](../../architecture/OBJECT_MODEL.md#L984-L999) follows an open source and saves the cells that formulas read. Neither the comment nor B1 changes which cell A1 reads. Unlike the [loss after a move](saved-link-price.md), neither price has ever moved.

## Check what was calculated and what the file contains

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/entry.sh named_price target/review-named-price
```

The [case](cases/entry.rs#L1580-L1668) uses the Classic workbook port, checks the reopened formula and compares both [calculated numbers](cases/entry.rs#L714-L720) by bits. The assertion failed with the three pairs above on clean isolated master `56909d80981e241045f79a959738f1271cc5b022`, Linux x86-64, Rust 1.94.1, default settings, automatic calculation. No random inputs or Excel run.

In a further 192 trials on `1f5844236` (same product code), **32 first files recalculated to zero** instead of 129 or, after changing 43 to 71, 213. Half were ordinary saves and half recovery copies. Workbook and sheet names failed equally often. In all 32 the live rebuild reported `MissingInput`, the saved formula had no result, and `xl/externalLinks/externalLink1.xml` had no price for Sheet1. The zero came from recalculating the reopened file. A second copy without edits gave the right amount in all 32.

The other 144 correct first files included all 64 direct references. The remaining 16 used a commented name with no second link. They refused calculation even after reopening (`dc-ylr`), a different outcome from a calculated zero. A second reference to the same sheet worked. Editing the source before saving helped when B1 came first.

## Redirecting a working name loses the new price

The same command also checks an order with **one link and no comment**. Put 43 in Sheet1!A1 and 71 in West!B1 of `sales.xlsx`. In the summary start with the original name pointing to Sheet1!A1 and `=CurrentPrice*3` in A1. This time put `=A1+17` in B1. Check that A1 gives 129. Change only the name's definition to `=[sales.xlsx]West!$B$1`. Rebuild, save once, close both files and rebuild the summary alone.

The reopened order costs **0 and the total is 17**. Defining the name as West!B1 from the start gives **213 and 230**, as three units at 71 plus 17 require. Both files have the same name definition and worksheet formulas. Only the second has 71 in the external link. The `Redirect` and `Fresh` rows reproduced on the same isolated master.

Of 608 further trials, 64 first copies lost 71, including 32 recovery copies and 32 after Redo. All 64 reported `MissingInput` before saving. The other 544 first copies and all 608 second copies gave the right amounts. I checked both results and the XML of every pair. Workbook and sheet names failed equally. Saving before changing the name or typing a note in the summary did not help. Undo, a direct reference, another cell on the same sheet and editing either price in the source before saving worked. All ten existing `name_` tests in `calc-skin-host`'s workbook test passed.

## Switching price lists drops 129 from the total

Keep `old.xlsx` open with 17 in Sheet1!A1. Use the original `sales.xlsx` with 43 and 53. Start `CurrentPrice` at `=[old.xlsx]Sheet1!$A$1`. Enter the original A1 and B1 formulas and `=A1+B1` in C1. A1 gives 51. Change only the name to `=[sales.xlsx]Sheet1!$A$1`, rebuild and save once. Close all three files and rebuild the summary alone.

The same command on clean isolated master `e7eda5eba4ecb56d28e30247dbe3ae2ec85b1efe` gave **54 instead of 183** (`SwitchBook`): A1 lost all three units at 43. With both lists open but the name pointing at `sales.xlsx` from the start (`BothOpen`), A1 gave 129 and C1 gave 183. The five earlier cases reproduced too.

In 528 further trials on `56909d809` (same product code), I checked calculated bits, formulas, names, file paths and saved inputs in 1,056 XLSX copies. The new list was `new.xlsx` and Sheet1 was called East.

- In 48 first copies the name pointed to the right file and sheet, but the link held only West's price. All 48 reopened at 54. Half were recovery copies and half followed Redo. Editing the old price didn't help. Editing the new price or saving twice did.
- In 64 first copies without B1, the name mentioned `new.xlsx` but the only link still pointed to `old.xlsx`. Both copies refused calculation (`dc-ylr`).
- The other 416 first copies agreed, including all direct references, fresh names and Undo controls. Linking B1 to East instead of West also worked.

**Hypothesis:** the [name writer](../../../crates/calc-host/src/names.rs#L277-L292) uses `RestoreNames` for a comment and [for a change of formula](../../../crates/calc-host/src/names.rs#L365-L390). The [link reader](../../../crates/calc-host/src/linked_books.rs#L236-L271) handles `SetName` but skips `RestoreNames`. With B1 already present, the [name formula](../../../crates/calc-host/src/names.rs#L117-L165) can already use `[1]` instead of `[sales.xlsx]`. The [file lookup](../../../crates/calc-fml/src/array_form.rs#L293-L300) skips numbered links. I found no matching report in either tracker or review.

## A second name can lose the price too

With `CurrentPrice` defined as `=BasePrice`, redirecting `BasePrice` from Sheet1 to West also lost the new price. On the [features workbook](../../../crates/calc-doc/tests/fixtures/dc_5sr/features.xlsx), 116 of 232 trials lacked a required price on **both** saves. All 116 reported `MissingInput` on reopening. The other 116 worked. Reading West directly before naming its price worked. The [fixed array comparison](saved-link-price.md#a-fixed-array-keeps-the-price-out-of-both-copies) reproduces the persistent loss starting from a blank workbook.

In contrast, changing names to use prices already present in the [existing links](../../../crates/calc-host/tests/fixtures/dc_ylr/) gave the expected numbers in all 184 XLSX and 184 XLSB trials, including Undo, Redo and reopening. Both comparisons used `e7eda5eba`. Saving a **new** external link in XLSB was refused (`dc-snz.14`).
