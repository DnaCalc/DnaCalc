# Sort A to Z moves a sighting into the filter heading

**Selecting the whole filtered range can change a total from 40 to 29.** Classic sorts the heading along with the visible records. Even if the heading happens to stay first, Reapply can reverse the latest sort. **Select just one cell in the sort column** instead. If the heading has already moved, Undo restores it.

## One visible record is enough

1. Enter `Site, Count`, `Ash, 11` and `Bay, 29` in A1:B3, one pair per row. Enter `=SUBTOTAL(109,B2:B3)` in D1 and `=SUM(B2:B3)` in E1. Turn on Filter for A1:B3 and show only Ash. This is a worksheet range, not a table.
2. Select **A1:B3 with A1 active**. Use Classic's **Sort A to Z** command, not the filter arrow's menu. Repeat on a fresh copy with only A1 selected.

| Selection | Row 1 with the arrows | Row 2 | Hidden row 3 | D1 | E1 |
|---|---|---|---|---:|---:|
| A1 | Site, Count | Ash, 11 | Bay, 29 | 11 | 40 |
| A1:B3 | **Ash, 11** | Site, Count | Bay, 29 | **0** | **29** |

There is only one visible data row, so sorting it should move nothing. The 11 is still in the sheet, but both formulas now start below it. Undo restores the original rows and results. Redo, saving, reopening and calculating in full reproduce the second line. Reapply does not repair the heading.

## Reapply can reverse the order without an edit

Start over with `Site, Count`, `Woods, 29`, `Pond, 53`, `Vale, 11` in A1:B4. Filter out Pond. Put `=B2+0` in F1. This time Site comes before both visible names, so an ascending sort can look correct even if it includes the heading.

| Command | Visible sites below Site | Direction the filter remembers | F1 |
|---|---|---|---:|
| Select A1 and sort Z to A | Woods, Vale | Descending | 29 |
| Select A1:B4 with A1 active and sort A to Z | Vale, Woods | **Descending** | 11 |
| Save, reopen, calculate in full | Vale, Woods | **Descending** | 11 |
| Select A1 and choose Reapply | **Woods, Vale** | Descending | **29** |

Reapply also reverses the order without saving. Sorting A to Z from just A1 or from A2:B4 with A2 active keeps Vale first on Reapply. Pond stays in row 3 throughout. Comparing the uncompressed XLSX parts before Reapply, the only difference from either control was **`descending="1"`** on `sortCondition` in `xl/worksheets/sheet1.xml`. The saved rows, formulas and results agreed.

## The same selection decision explains both symptoms

The [ribbon](../../../apps/dna-skin-runtime/data/excel-365-win-en-us.ribbon.json#L1293-L1296) and [cell menu](../../../apps/dna-grid/src/cell_menu.rs#L35-L41) call [quick sort](../../../apps/dna-kit/src/sort_dialog.rs#L116-L136). For a rectangle it submits `header: false` before looking up the filter. A single cell in the same list goes through [sort_column](../../../apps/dna-kit/src/sort_dialog.rs#L95-L102), which sets `header: true`. The [filter arrow](../../../apps/dna-grid/src/filter_menu.rs#L253-L260) also uses that path.

The [workbook command](../../../crates/calc-skin-host/src/batch.rs#L3203-L3228) passes this flag to [the sort](../../../crates/calc-host/src/actions.rs#L3003-L3017). It starts on row 1 instead of 2. The [filter remembers the new direction](../../../crates/calc-host/src/actions.rs#L3404-L3419) only for a sort starting immediately below its heading. [Reapply](../../../crates/calc-host/src/filter.rs#L355-L385) therefore uses the earlier direction. If this was the first sort, the filter remembers no direction at all.

The selected rectangle exactly matches a known filter. This does not require guessing a heading for an [ordinary unfiltered selection](../../../apps/dna-calc-preview/tests/smoke/cases.rs#L11854-L11872). This case uses no [color sample](color-sort-heading.md), no [filter search](filter-keys.md) and no table. The second sort moves two records, unlike the [earlier sort-column case](saved-sort-column.md).

## What the model found

The first search asked whether visible records sort in order while hidden records stay put and each site keeps its count. It passed all 7,080 five-command trials with two adjacent lists. Those trials explicitly told the workbook that the range **had a heading**. They could not detect Classic failing to tell it that.

Reading the selection code suggested the first example. The native worksheet showed the heading move. I then modeled **which rows take part and when the filter remembers the direction**, and asked whether Reapply can change an already sorted list with unchanged inputs. Before I tried it in Classic, [TLC](cases/FilterHeading.tla) found `D X P`: descending on one cell, ascending on the full rectangle, Reapply. It chose the names that leave Site first. Inserting `W` before `P` checks the saved direction too.

The model allows up to four commands, each at most once. It stops changing the list after a heading moves or after Reapply, but permits a final reopen. It omits the stationary hidden row. With `Protect = TRUE` it excludes the heading from the full selection. Both properties then hold in 498 states. This is a comparison model, not a product repair.

On `fd02ae29d`, `46f6a84f3` and `c51fa6c64` I replayed every nonempty history from the original model with three records, including the hidden Pond. Each build gave the predicted order and direction in all 376 trials. Compared with the protected model:

| Result after reopening | Files per build |
|---|---:|
| Heading moved into the data | 41 |
| Heading stayed first but Reapply reversed the rows | 6 |
| Rows correct but previous descending direction still stored | 13 |
| Rows correct but no direction stored | 5 |
| Both rows and direction correct | 311 |

All 65 differences required selecting the whole list. All 376 files matched part for part across the three builds. As a control, on `fd02ae29d` I used A1 instead of the full selection in the protected model's 496 histories. None moved a heading or reversed the order on Reapply. This larger search can continue past a sort that would have moved the heading.

## Run both examples

```sh
bash docs/reviews/codex/cases/filter-heading.sh target/filter-heading
```

The [native case](cases/filter-heading.sh) uses Classic's selection, commands and workbook service. It checks the filter bounds, calculated results, Undo and Redo for changed rows, reopening and full calculation before comparing both examples with their controls. On clean isolated Linux master `c51fa6c64791690925efd2bece7a19ef970ef96b`, only the final comparison failed, reporting both differences.

To reproduce the traces with [TLC 2.19](README.md#calculation-progress-and-parallel-results), run each check separately. The first two should report an invariant violation. The last should finish without one.

```sh
mkdir -p target/filter-trace
cp docs/reviews/codex/cases/FilterHeading.{tla,cfg} target/filter-trace/
cd target/filter-trace
sed 's/Header Stable/Stable/' FilterHeading.cfg >Stable.cfg
sed 's/Protect = FALSE/Protect = TRUE/' FilterHeading.cfg >Protect.cfg
tlc -workers 1 FilterHeading.tla
tlc -workers 1 -config Stable.cfg FilterHeading.tla
tlc -workers 1 -config Protect.cfg FilterHeading.tla
```

The [recorded Excel rule](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L84) concerns visible rows. It does not settle how Excel treats these exact selections. I used native Linux commands, not mouse clicks or live Excel. [Windows Excel question](excel-questions/filter-heading.md)
