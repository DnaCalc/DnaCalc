# Paste swaps prices between grouped worksheets

**Open · 2026-12-30 · DNA Calc Classic**

Copy a price from each of two grouped sheets to the same two tabs in another workbook. If just one workbook has been saved and reopened, Classic can put each price on the other sheet. **The orders save as 58 and 51 instead of 34 and 87.** The formulas still multiply correctly, and the sum of the two prices still looks right.

## Two orders, one Copy

1. In a blank workbook put 29 in Sheet1!A1. Press Shift+F11 to insert Sheet2 before Sheet1. Put 17 in Sheet2!A1. Save a copy as Prices.xlsx and open that copy.
2. In a second window of the same application, make a blank workbook with the same tabs in the same order. Put `=A1*3` in Sheet1!B1 and `=A1*2` in Sheet2!B1. Leave A1 empty on both.
3. In Prices.xlsx group both tabs with Sheet2 active. Copy A1. Group both destination tabs with Sheet2 active and paste at A1. Save the destination as XLSX and reopen it.
4. Compare with copying from the original, still open workbook instead of Prices.xlsx.

| Source | Sheet2 price | Sheet2 order | Sheet1 price | Sheet1 order |
|---|---:|---:|---:|---:|
| Original | 17 | 34 | 29 | 87 |
| Reopened copy | **29** | **58** | **17** | **51** |

The two sources have the same names, tab order, active tab, selection and amounts. Both send 17 as the active cell's clipboard text. Reopening an unchanged source should not change which order receives that 17. [Classic's grouped copy test](../../../apps/dna-shell/tests/grouped_sheets.rs#L147-L172) checks distinct amounts within one workbook. Even if copying between groups were unsupported, silently reversing the prices is unsafe. This comparison needs no assumption about how Excel pairs different groups.

## Reproduce

```sh
CASE=sheet_prices CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/old-cut.sh
```

The [case](cases/old-cut.sh#L238-L299) drives Classic's native pages and workbook service, returning the copied text through the clipboard bridge. On a fresh build of isolated master `9a3bc227c8e9d69f7c3c988f301192ff02447fb4`, Linux x86-64, Rust 1.94.1, default settings, no random inputs, the last assertion failed for the reopened source. The case checked both saved totals, Undo back to two blanks and zeros, Redo and a second reopening. Neither source changed. All 23 existing clipboard tests passed. No browser, OS clipboard or Excel involved.

## The tab order stays the same while the internal numbers change

Sheet2 and Sheet1 had internal numbers 1 and 0 when created and 0 and 1 after reopening. With just the **destination** reopened instead, the prices also switched. With both reopened they landed correctly.

I tried two and three tabs, every active tab, and both plain text and the page's own tagged table. In 20 grouped copies with just one workbook reopened, all 20 reversed the prices. With three tabs the middle price stayed in place. The other 20 grouped copies and all 80 single-source controls were correct. All 40 attempts to paste a group onto one sheet were refused without a change. I checked the saved results and, for accepted pastes, Undo, Redo and reopening again. The 80 trials with a fresh destination used the Classic build from `df2690466` (only fixtures changed through `0da35b027`), the 80 with a reopened destination used `9a3bc227c`.

**Hypothesis:** the [receiving window takes over the copy](../../../crates/calc-skin-host/src/lib.rs#L2366-L2382) and [keeps the original snapshots](../../../crates/calc-host/src/runtime/feed.rs#L258-L266). The [group check](../../../crates/calc-skin-host/src/batch.rs#L752-L774) checks the number of sheets, then [Paste selects the snapshot by sheet ID](../../../crates/calc-skin-host/src/batch.rs#L1586-L1602). The [runtime contract](../../../crates/calc-host/src/runtime/feed.rs#L95-L101) says those IDs repeat between workbooks.

I found no prior report of the reversal in either tracker or review index. dc-971p.74 covers same-group copies. dc-mlgfi mentions a refusal for cutting several sheets across workbooks. This case uses one Copy and no Cut.

## Equal prices hide the wrong links

With Paste Link the orders can look right until a price changes. In both workbooks insert two sheets with Shift+F11, giving Sheet3, Sheet2, Sheet1 in that order. In Prices.xlsx put 17 in A1 on all three sheets and reopen it. In a new workbook put `=A1*2`, `=A1*3` and `=A1*4` in B1 on the respective sheets and `=5+6` in Sheet2!A1.

Group only Sheet3 and Sheet1 in each workbook, with Sheet3 active. Copy A1 from Prices.xlsx and use Paste Link at A1 in the other window. The orders show 34, 33 and 68. Ungroup the source and change **only Sheet3!A1 to 73**. Save and reopen both files.

| Reopened before Paste Link | Sheet3 order | Sheet2 order | Sheet1 order |
|---|---:|---:|---:|
| Both workbooks | 146 | 33 | 68 |
| Prices.xlsx only | **34** | 33 | **292** |

In the second row Sheet3!A1 already read `=[Prices.xlsx]Sheet1!$A$1` before the edit, and Sheet1!A1 read `=[Prices.xlsx]Sheet3!$A$1`. The [existing link test](../../../crates/calc-skin-host/tests/macro_feed.rs#L2703-L2710) checks that changing the copied cell updates its linked result. Here it updates the other order. The saved formulas and totals matched the live ones in both rows. The reopened totals alone do not demonstrate recalculation: the [default policy for links from a file](../../../crates/calc-host/src/linked_books.rs#L448-L454) declined an update in a separate trial after reopening.

```sh
CASE=sheet_links CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/old-cut.sh
```

The [linked case](cases/old-cut.sh#L307-L398) failed on isolated master `5af6e43007ba5f7f3a4c3191bd163c1e0278ba97` with the settings above. The original case also still failed. All 23 existing clipboard tests passed.

In 160 trials with three or four tabs, 32 grouped copies selected the outer tabs with just one workbook reopened. All 16 Paste Link trials swapped the links, including eight with equal prices. Paste Values swapped all eight distinct pairs. The eight equal pairs were indistinguishable. With other nonadjacent pairs, 32 attempts were refused without changing the workbook. The 64 grouped copies with both or neither workbook reopened and all 32 single-sheet controls agreed. The unselected sheets stayed intact. For all 128 accepted pastes I checked Undo and Redo of the paste and the price change, and reopened XLSX copies before and after the edit.
