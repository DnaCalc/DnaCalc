# A second Paste duplicates a price already moved to another workbook

**Open · 2026-12-30 · DNA Calc Classic**

Cut 17 from one workbook and paste it into another. With the clipboard unchanged, press Ctrl+V at the next cell. When the clipboard supplies only text, Classic **writes 17 again over a formula and saves 34 instead of 57**. A third window can repeat the move's value even when the clipboard keeps the original table and its copy number.

## One Cut and two pastes

1. In two windows of one application put 17 and 29 in the first workbook's A1:A2. Put `=8*5` in the second workbook's B2 and `=SUM(B1:B3)` in B4.
2. Cut **A1 alone**. In the second window paste at B1. The first A1 empties, B1 holds 17 and B4 shows 57. The Cut mark is gone.
3. Without copying anything, select B2 and paste again. Save and reopen both XLSX files.

| Clipboard data returned both times | Second Paste | Reopened B2 | B4 |
|---|---|---|---:|
| Classic's table with its copy number | Refused | `=8*5` | 57 |
| Classic's exact text `17\r\n` | Accepted | 17, formula gone | **34** |

[Classic's own test](../../../apps/dna-shell/tests/system_clipboard.rs#L127-L143) requires a spent Cut to refuse the old text, but accept different text. The [earlier repair](https://github.com/DnaCalc/DnaCalc/commit/4e772abc14) and dc-drsgm cover the same window. In twelve further trials with Ctrl+V or menu Paste, the same window refused both repeats. The other window refused the table but entered the repeated text. Both accepted new text `7` correctly. Unlike [old-cut](old-cut.md), there was no pending Cut on the second Paste and no new input.

## A third window saves 28 instead of 51

Before cutting, open a third workbook in the same application. Give it 11 in B1, `=8*5` in B2 and `=SUM(B1:B3)` in B4. Make the first move as above, then paste the unchanged table at **B2 of the third workbook**. The first two books still show the correct move. The third has no pending Cut in either trial.

| When the third window processes updates | Second Paste | Reopened B2 | B4 |
|---|---|---|---:|
| After Cut and again after the first Paste | Refused | `=8*5` | 51 |
| Only after the first Paste | Accepted | 17, formula gone | **28** |

The [clipboard test](../../../apps/dna-shell/tests/system_clipboard.rs#L509-L529) requires the unchanged table to work only once. The [cross-workbook test](../../../crates/calc-skin-host/tests/macro_feed.rs#L2730-L2746) also rejects a second move. The only difference above is when the third page takes its [waiting updates](../../../apps/dna-shell/tests/page/mod.rs#L144-L171).

In 72 further trials, eight of twelve repeats with the old table overwrote the formula: all four delayed windows and all four opened after the move. All twelve text repeats overwrote it. The first Paste could use either format and the second could use Ctrl+V or menu Paste. All 48 controls accepted a fresh Copy of 17, an untagged table with 17 or new text `7`. Checked all three XLSX files. Undo restored the formula and Redo repeated the loss.

Rejecting every 17 would break a fresh Copy. In 64 trials I copied `=A3+6` showing 17 from either of the first two workbooks. In the third, B2 correctly held `=A2+6`. Its total was 48 with A2 at 31 and 58 with A2 at 41, including after reopening.

## Reproduce

```sh
CASE=spent_cut CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/old-cut.sh
CASE=third_window CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/old-cut.sh
```

The [two-window case](cases/old-cut.sh#L98-L148) returns the page's own output twice at the native clipboard bridge. On clean isolated master `879c2d2fa429af7ffff62036539b35777ab9f153`, Linux x86-64, Rust 1.94.1, defaults, no random inputs, the final assertion failed on the text repeat. All 23 existing clipboard tests passed. The [page accepts plain text without a table](../../../apps/dna-calc-preview/src/system_clipboard.rs#L39-L48) and the [menu reader can return text alone](../../../apps/dna-formula-ui/src/clipboard.rs#L57-L65). No browser, OS clipboard or Excel tested.

On a fresh build of isolated master `df26904663ca356d8e2217c9f84227b7cc408e0c` with the same settings, both cases failed at their final assertions. The [three-window case](cases/old-cut.sh#L150-L189) saved 51 in the control and 28, 51, 28 after the repeat, Undo and Redo. All 23 clipboard tests passed again. The wider trials used the unchanged page and workbook code built at `879c2d2fa`.

## Where to look

**Hypothesis:** a [window that saw the Cut](../../../apps/dna-kit/src/paste_special.rs#L243-L269) remembers the other page's copy number but has no record of its text. The [table check](../../../apps/dna-kit/src/paste_special.rs#L513-L539) recognises a spent Cut by number only if the window recorded it. The [text check](../../../apps/dna-kit/src/paste_special.rs#L541-L556) can no longer match it once the mark ends. Check a window restored from a background tab too. I found no separate report of the repeat in either tracker or review index.
