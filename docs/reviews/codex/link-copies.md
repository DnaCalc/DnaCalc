# Pasting into B1 again removes B2's hyperlink

**No fault.** [Excel for Windows, set 37](../codex-answers.md#entries-links-and-text-to-columns-answered-on-2-january-2027-set-37) also makes one link over the pasted range. Replacing part removes the whole link. The model correctly predicted the loss. The assumption that every pasted cell acquired an independent link was wrong.

**B2 keeps its number and loses the link to the field notes.** This happens after pasting one linked cell into B1:B2 in one go, then pasting the same cell into B1 alone. The loss survives saving and reopening. Pasting into B1 and B2 separately the first time kept both links.

## Two pastes show the difference

1. In a blank Classic worksheet put `11` in A1 and `Lake notes` in D1. Give A1 a hyperlink to D1 on this sheet. Keep the count as a number. Enter `=SUM(B1:B2)` in C1.
2. Copy A1, select B1:B2 and paste. Both cells show 11 and link to D1. C1 gives 22.
3. Copy A1 again. Select **only B1** and paste. B1 still links to D1. B2 no longer has a link. Both counts and the sum are unchanged. Undo restores B2's link. Redo removes it. Save as XLSX and reopen to check it again.

| First paste of A1 | Links before repeating B1 | Links after repeating B1 | Sum |
|---|---|---|---:|
| B1:B2 together | B1, B2 | B1 only | 22 |
| B1 then B2 separately | B1, B2 | B1, B2 | 22 |

Only the separate pastes make independent links. There was no range link in the source. Neither a filter nor Skip blanks is involved. Reopening between the pastes makes no difference.

## One link record replaces two copies

[Paste](../../../crates/calc-host/src/copy_metadata.rs#L953-L958) uses the same [area calculation](../../../crates/calc-host/src/copy_metadata.rs#L139-L194) as formatting rules. It [joins adjacent copies](../../../crates/calc-host/src/copy_metadata.rs#L80-L117). One paste produces a single hyperlink with `ref="B1:B2"`. Two pastes produce `ref="B1"` and `ref="B2"`. At first the [grid](../../../crates/calc-skin-host/src/query.rs#L1082-L1100) finds a link for either cell in both versions.

The next paste [deliberately removes a whole hyperlink on any overlap](../../../crates/calc-host/src/copy_metadata.rs#L943-L951). That removes B2's link with B1's only in the first version. The [existing test for a partly selected link](../../../crates/calc-host/tests/round_trip.rs#L28223-L28262) exercises Sort. The [filtered Paste case](filtered-rules.md) concerns rows excluded from a destination.

In eight scratch files I exchanged only the destination hyperlink elements, in both directions, with two targets and both axes. Every other byte in each uncompressed part agreed. All eight outcomes reversed on the next paste. Counts, notes, tooltips on surviving links and totals agreed. An independent reader, openpyxl, also found the missing neighbor in both the vertical and horizontal examples after the second paste.

## What the models found before the workbook runs

Reading the code suggested checking the grouping. [TLC](cases/LinkCopies.tla) chose a two-command counterexample before the native run. It tried six intervals across three sites with two linked sources and one plain source. `Selected` checks only pasted cells. `Repeat` also checks the other cells when the second paste repeats the same source inside the first selection.

| Command | Numbers | Independent links assumed | Shared link in the model |
|---|---|---|---|
| Start | 13, 17, 19 | none | none |
| Paste Lake at sites 1 and 2 | 11, 11, 19 | Lake, Lake, none | Lake, Lake, none |
| Paste Lake at site 1 | 11, 11, 19 | Lake, Lake, none | Lake, **none**, none |

`Selected` passed all 324 pairs. In 66, a site outside the second selection lost its link. In 18 of those the second command merely repeated part of the first. Keeping the copies separate in the model passed all three checks and completion in 343 states including the initial state and the 18 one-command histories.

On isolated [master 2784ea83e](https://github.com/DnaCalc/DnaCalc/commit/2784ea83eab98821e79addeb38d9049fa4f29d93), I ran all 324 pairs along rows and columns, with and without reopening between pastes. I repeated those trials making the first copies individually. In 2,592 trials, all 14,016 observed states agreed with the predictions. The grouped copies lost 336 links in 264 trials. All 1,296 separate-copy controls kept the right links. I checked Undo and Redo for the 2,472 second pastes that changed the workbook. The other 120 left both revision and contents unchanged. The 3,888 intermediate and final files confirmed the saved links and notes as well as the numbers.

## Changing just the order can lose 30 of 32 links

[Lean](cases/LinkCopies.lean) predicted a larger difference before the longer worksheet runs. Copy the same linked cell to each adjacent pair once. In order down the column, each new pair erases the previous pair's link. Only the last two cells have links. For an even length, finish with the nonoverlapping pairs that cover the column and **all** cells have links. For example:

| Paste destinations, in order | Linked cells at the end | Sum |
|---|---|---:|
| B1:B2, B2:B3, B3:B4 | B3, B4 | 44 |
| B2:B3, B1:B2, B3:B4 | B1, B2, B3, B4 | 44 |

I tried 2, 4, 6, 10, 16 and 32 cells in both directions on both axes, with and without reopening between commands. All 96 trials agreed before and after a final save and reopen. The 40 longer sequential runs lost 464 links. All 1,120 destination numbers and notes and all 96 sums were correct. The proof concerns the record rule. The worksheet runs check how far it describes DNA Calc.

## Fill Right can remove the source link

Start on a fresh sheet with only the linked 11 in A1 and its target in D1. Select A1:C1 and press Ctrl+R. All three cells now link to D1. Select B1:C1 and press Ctrl+R again. **Neither B1 nor C1 keeps the shared link.** A1 keeps its own. All three cells still show 11 after reopening. If the first two copies are made with Ctrl+R on A1:B1 and then B1:C1, the repeat leaves all three links working.

The [updated case](cases/link-copies.sh) reproduced both losses and both controls on [master 0ed078a29](https://github.com/DnaCalc/DnaCalc/commit/0ed078a29fc2a4199319a66cc44d5dbf0733a7f8). This time a property check exposed the symptom. TLC generated pairs of Fill Right and Fill Down commands without modeling hyperlink records. The native replay checked that each formula brought its own link, kept the destination note and left its source alone. Only the workbook showed the missing link.

On each of `e69fefc87` and `0ed078a29`, 57 of 768 trials lost 93 links. A narrower Fill Right erased 54 source links. Fill Down in the middle column after Fill Right erased 39 links in the column to its right. The saved references matched the same grouping and overlap rule as Paste. All formulas, their results and the notes agreed. This does not require a filter, unlike the [loss of sparklines](filter-line.md).

## Run the case and model

```sh
bash docs/reviews/codex/cases/link-copies.sh target/link-copies
lean docs/reviews/codex/cases/LinkCopies.lean
mkdir -p target/link-model
cp docs/reviews/codex/cases/LinkCopies.{tla,cfg} target/link-model/
(cd target/link-model && tlc -workers 1 LinkCopies.tla)
```

The [Classic case](cases/link-copies.sh) now checks all four results against Excel. On [10abf90b0](https://github.com/DnaCalc/DnaCalc/commit/10abf90b034915b23d7bcfaa5bf08f82cdead75f), only B1 retained the link after the combined paste and repeat. Neither B1 nor C1 retained it after the combined fill and repeat. Both separate-copy controls retained both links after reopening.

TLC reports `Repeat` violated. To enumerate all pairs, leave just `Selected` on the invariant line in the copied configuration. To check the alternative, set `Separate = TRUE` and list `Selected Repeat Local`.

Native Linux, using Classic's page and clipboard bridge for the short case and workbook commands for the wider checks. No physical clipboard, browser or live Excel. The [Windows Excel question](excel-questions/link-copies.md) and its answer distinguish repeated copies from an original range hyperlink.
