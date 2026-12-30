# A saved link keeps the old sheet names and swaps two prices

**Open · 2026-12-30 · DNA Calc**

Exchange the names of two price sheets. The summary still calculates **121** and saves the right formulas. Reopen it without the price book and recalculate: **109**. Typing an unrelated note and saving can put that wrong total in the file. Adding a new sheet instead leaves the summary unable to calculate the second order at all.

## Change the names, not the prices

1. Open sales.xlsx and summary.xlsx in the same application. In sales.xlsx put 17 in Sheet1!A1. Add a sheet called Rates and put 29 in Rates!A1. In summary.xlsx enter `=[sales.xlsx]Sheet1!A1*2` in A1.
2. Save both files, close both and reopen sales.xlsx followed by summary.xlsx.
3. In summary.xlsx enter `=[sales.xlsx]Rates!A1*3` in B1 and `=A1+B1` in C1. In sales.xlsx rename Sheet1 to Temp, Rates to Sheet1, then Temp to Rates. The sheet now named Rates holds 17. Sheet1 holds 29.
4. Rebuild the calculation and save the summary. Close both. Reopen **only summary.xlsx**, without updating links, and rebuild.

For the control omit the three renames. For the missing sheet case also defer adding Rates and entering 29 until just before entering B1 in step 3.

| Change | Before Save | A1 after reopening | B1 | C1 |
|---|---|---:|---|---|
| No renames | 34, 87, 121 | 34 | 87 | 121 |
| Exchange names | 34, 87, 121 | **58** | **51** | **109** |
| Add Rates after reopening | 34, 87, 121 | 34 | No cached sheet (dc-ylr) | Missing input B1 |

**Expected: all three files give 34, 87 and 121.** The orders still buy two at 17 and three at 29. DNA Calc [follows a rename](../../../crates/calc-host/src/link_positions.rs#L1-L3) and [keeps the last values for a closed source](../../../crates/calc-host/src/linked_books.rs#L1-L4). The [existing two-sheet test](../../../crates/calc-host/tests/external_links.rs#L30-L38) starts with both names already present.

## The formulas follow the names but the saved prices do not

After the exchange the worksheet correctly stores `[1]Rates!A1*2` and `[1]Sheet1!A1*3`. In `xl/externalLinks/externalLink1.xml` the price at `sheetId="0"` is 17 and the one at `sheetId="1"` is 29. But `sheetNames` still lists `Sheet1` then `Rates`. This gives the first order 29 and the second 17. When Rates was added late, the list has only `Sheet1`. Unlike the [missing price after a move](saved-link-price.md), this requires no Cut, and a second save still omits the name.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/entry.sh added_link_sheet target/review-added-link
```

The [case](cases/entry.rs#L636-L704) checks both saved formulas and compares the three calculated numbers by bits before saving and after reopening. The final assertion failed on a clean build of isolated DNA Calc master `1f58442364ba29018e67f290ee02708e8a335cf1`, Linux x86-64, Rust 1.94.1, default settings, automatic calculation. No random inputs or Excel run.

In **224 further XLSX files** with both links established before renaming, the live values, rebuilt results, saved formulas and worksheet totals were right. On reopening alone, 32 files reversed the two prices, 48 could not find a renamed sheet and 144 agreed. The 32 reversals followed an exchange or Redo of it, half ordinary saves and half recovery copies. Undo worked, as did exchanging names before the first reopen. Tried a quoted name, immediate and delayed updates, and changing 17 to 43.

I opened 128 of those files alone and typed `note` in E3 without requesting a rebuild. In the 32 exchanges that had reversed the prices, Save replaced 121 with 109 or 173 with 187 in the worksheet XML, 16 times each. The formulas stayed the same. All 96 controls kept the right amounts. I reopened and rebuilt each saved copy.

## Adding a sheet also leaves the old list in place

On `8329dced3bab40bb999957d547e3484aab89471e`, in **288 further XLSX files**, all formulas, worksheet results and both prices were present. All 36 cases where the link had been reopened before the new sheet was added lost its name and refused B1 and C1. Half were ordinary saves and half were recovery copies. I checked every file and recalculated it alone. The other 252 worked, including saving without reopening and reopening before creating the first link. Tried `Rates`, `Jan 5`, `Tom's`, changing 29 to 43, Undo and Redo, an unrelated edit and a second save.

In 48 more trials I reopened both files, just one or neither, recreating any unopened book from the same entries. The 12 failures all used a reopened summary and a later addition of Rates. Saving sales.xlsx before or after typing the second link made no difference. All 18 existing `external_links` integration tests passed.

**Hypothesis:** [renaming](../../../crates/calc-host/src/link_positions.rs#L235-L253) and [entering a new reference](../../../crates/calc-host/src/linked_books.rs#L356-L373) update the names in memory. A [new link](../../../crates/calc-doc/src/save/external_links.rs#L122-L139) writes all the names. [Updating an existing link](../../../crates/calc-doc/src/save/external_links.rs#L29-L53) [replaces the values](../../../crates/calc-doc/src/save/external_links.rs#L186-L238) but leaves the old list of names. The [reader](../../../crates/calc-doc/src/load/external.rs#L274-L315) pairs values with those names. Check changes to a link's source too. I found no matching report in either tracker or review. dc-ylr covers reading existing values. dc-17fbn and dc-9420z cover updates while both workbooks are open.
