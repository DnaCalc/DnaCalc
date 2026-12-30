# A linked order loses the name of the new price sheet

**Open · 2026-12-30 · DNA Calc**

Add a sheet to a price book after reopening a summary that already links to it. The summary calculates **121** and saves both prices. Reopen the summary on its own and it can no longer calculate the second order or the total. Its link lists only the first sheet.

## Change when the second sheet is added

1. Open sales.xlsx and summary.xlsx in the same application. In sales.xlsx put 17 in Sheet1!A1. In summary.xlsx enter `=[sales.xlsx]Sheet1!A1*2` in A1.
2. Save both files, close both and reopen sales.xlsx followed by summary.xlsx.
3. Add a sheet called Rates to sales.xlsx. Put 29 in Rates!A1. In summary.xlsx enter `=[sales.xlsx]Rates!A1*3` in B1 and `=A1+B1` in C1. Rebuild the calculation and save the summary.
4. Close both. Reopen **only summary.xlsx**, without updating links, and rebuild. For the control, create Rates with 29 before entering the first formula in step 1. Keep the second formula and total until step 3 in both trials.

| When Rates was added | Before Save | A1 after reopening | B1 | C1 |
|---|---|---:|---|---|
| Before the first link | 34, 87, 121 | 34 | 87 | 121 |
| After reopening | 34, 87, 121 | 34 | No cached sheet (dc-ylr) | Missing input B1 |

**Expected: both files give 34, 87 and 121.** They have the same prices and formulas. DNA Calc [keeps the last values for a closed source](../../../crates/calc-host/src/linked_books.rs#L1-L4). The [existing two-sheet test](../../../crates/calc-host/tests/external_links.rs#L30-L38) starts with both names already present.

## The price is present but has no sheet name

Both copies contain the formula `[1]Rates!A1*3` and its saved result 87. In `xl/externalLinks/externalLink1.xml` both have 17 under `sheetId="0"` and 29 under `sheetId="1"`. The working copy lists `Sheet1` and `Rates` in `sheetNames`. The failing one lists only `Sheet1`. The saved total of 121 does not count as a recalculation. Unlike the [missing price after a move](saved-link-price.md), this requires no Cut, and a second save still omits the name.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/entry.sh added_link_sheet target/review-added-link
```

The [case](cases/entry.rs#L636-L691) compares the three calculated numbers by bits before saving and after reopening. The final assertion failed on a clean build of isolated DNA Calc master `8329dced3bab40bb999957d547e3484aab89471e`, Linux x86-64, Rust 1.94.1, default settings, automatic calculation. No random inputs or Excel run.

In **288 further XLSX files**, all formulas, worksheet results and both prices were present. All 36 cases where the link had been reopened before the new sheet was added lost its name and refused B1 and C1. Half were ordinary saves and half were recovery copies. I checked every file and recalculated it alone. The other 252 worked, including saving without reopening and reopening before creating the first link. Tried `Rates`, `Jan 5`, `Tom's`, changing 29 to 43, Undo and Redo, an unrelated edit and a second save.

In 48 more trials I reopened both files, just one or neither, recreating any unopened book from the same entries. The 12 failures all used a reopened summary and a later addition of Rates. Saving sales.xlsx before or after typing the second link made no difference. All 18 existing `external_links` integration tests passed.

**Hypothesis:** [entering the new reference](../../../crates/calc-host/src/linked_books.rs#L356-L373) adds the sheet in memory. A [new link](../../../crates/calc-doc/src/save/external_links.rs#L122-L139) writes all the names. [Updating an existing link](../../../crates/calc-doc/src/save/external_links.rs#L29-L53) [replaces the values](../../../crates/calc-doc/src/save/external_links.rs#L186-L238) but leaves the old list of names. The [reader](../../../crates/calc-doc/src/load/external.rs#L274-L315) pairs values with only the names it sees. Check renamed sheets and changes to a link's source too. I found no matching report in either tracker or review. dc-ylr covers reading values already in a file.
