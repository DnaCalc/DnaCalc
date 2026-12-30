# Pasting one price erases the formula below it

**Open · 2026-12-30 · DNA Calc Classic**

Pasting the single digit `7` at B1 clears B2 if the last Copy in Classic contained 7 followed by blank cells. **The total reopens as 7 instead of 47.** Undo brings the formula back. Redo loses it again.

## The new text has only one row

1. In a blank workbook enter 7 in A1, `=8*5` in B2 and `=SUM(B1:B3)` in B4. Leave A2:A3 empty.
2. Select A1:A3 and press Ctrl+C. Classic sends `7\r\n\r\n\r\n` to the clipboard.
3. In a plain text editor copy just `7`, without a line ending. Select B1 in Classic and paste. Compare with pasting a one-cell table containing 7 in an otherwise identical run.

| Input at B1 | B1 | B2 after reopening XLSX | B4 |
|---|---:|---|---:|
| One-cell table | 7 | `=8*5` | 47 |
| Plain text | 7 | Empty, no formula | **7** |

[Classic takes external text as typed, one field per cell](../../../apps/dna-kit/src/system_clipboard.rs#L176-L179). The [existing test](../../../apps/dna-shell/tests/system_clipboard.rs#L89-L109) does this after a workbook Copy. Removing one optional line ending cannot turn three rows into one. The [text reader](../../../crates/calc-skin/src/clipboard.rs#L251-L297) distinguishes the two inputs. The receiving cell is the only field in the new text. Nothing was pasted at B2.

## Reproduce

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/one-price.sh
```

The [case](cases/one-price.sh) uses the real page and workbook service, supplying the text or decoded table at the clipboard bridge. It checks the cells after Paste, Undo, Redo and reopening an XLSX copy. No browser, OS clipboard or Excel involved. On clean isolated master `879c2d2fa429af7ffff62036539b35777ab9f153`, Linux x86-64, Rust 1.94.1, defaults and no random inputs, all 23 existing clipboard tests passed. The last assertion of this case failed: B2 had no formula and B4 held 7.

In a second example B2:B4 held `=8*5`, 13 and 31. After copying 7 with one, two or three trailing blanks, pasting just `7` gave totals of 51, 38 and 7 instead of 91. Copying only A1 gave 91. In all four setups a one-cell table gave 91 and the text `9` gave 93.

## Where to look

**Hypothesis:** [same_text](../../../apps/dna-kit/src/system_clipboard.rs#L157-L162) strips every trailing line break from both strings. [Paste](../../../apps/dna-kit/src/paste_special.rs#L541-L556) then uses the old workbook selection instead of reading the new text. Check the reverse order too: an external column can end with genuine blank rows. The table route [checks the whole shape](../../../apps/dna-kit/src/paste_special.rs#L513-L535). The tracker notes on dc-drsgm discuss identical clipboard text and a consumed Cut. Here the texts differ, and no Cut is necessary. I found no earlier report in either tracker or review index.
