# Pasting a new price completes an old Cut in another workbook

**Open · 2026-12-30 · DNA Calc Classic**

After cutting two prices in one window, copy the digit `7` from a text editor and paste it into another window. Classic **empties the first workbook's two cells and replaces a formula in the second**. Both changes survive saving. The 7 never appears.

## Reproduce with two blank workbooks

1. Open two workbooks in separate windows of one application. In the second, put `=8*5` in B2 and `=SUM(B1:B3)` in B4.
2. In the first, enter 17 in A1 and 29 in A2. Select A1:A2 and press Ctrl+X. The clipboard now holds `17\r\n29\r\n` as text.
3. Copy just `7` in a text editor. In the second workbook select B1 and press Ctrl+V. Save both as XLSX and reopen.

| Clipboard replacement | First A1:A2 | Second B1 | Second B2 | Second B4 |
|---|---|---:|---|---:|
| One-cell table with 7 | 17, 29 | 7 | `=8*5` | 47 |
| Plain text `7` | Both empty | 17 | 29, formula gone | **46** |

[Classic enters external text as typed](../../../apps/dna-kit/src/system_clipboard.rs#L176-L179). A different clipboard entry [supersedes the workbook copy](../../../apps/dna-shell/tests/system_clipboard.rs#L91-L108). The price, number of rows and text all changed. This differs from [losing the blank rows of an earlier Copy](one-price.md): here there are no blanks, and even one old price of 17 replaces a new price of 7.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/old-cut.sh
```

The [case](cases/old-cut.sh) joins two Classic pages with [the application's windows](../../../crates/calc-skin-host/src/own_windows.rs#L90-L130). It checks the published text, the other window's pending Cut, and the two workbooks before saving and after reopening separate copies. The last assertion failed on isolated master `879c2d2fa429af7ffff62036539b35777ab9f153`, Linux x86-64, Rust 1.94.1, defaults, no random inputs. All 23 existing clipboard tests passed. These are native page and workbook tests at the [paste event](../../../apps/dna-calc-preview/src/system_clipboard.rs#L22-L48), without the browser, OS clipboard or Excel.

In a further 24 trials, Copy and Cut of one, two or three prices all substituted the old prices for plain text `7`. The three cuts also cleared A1 in the first workbook. All six one-cell tables and six plain text pairs `7` and `9` separated by a tab put 7 in B1 and left A1 and B2 alone. The six original clipboard texts still transferred the original prices. With just 17 marked, the wrong total was 57 instead of 47.

## Where to look

**Hypothesis:** the [second window](../../../apps/dna-kit/src/paste_special.rs#L243-L269) knows the other range's size. [Elsewhere::fits](../../../apps/dna-kit/src/paste_special.rs#L97-L104) accepts any text with the same first-row width and at most that many rows. [Paste](../../../apps/dna-kit/src/paste_special.rs#L541-L556) can then [move the other workbook's cells](../../../apps/dna-kit/src/paste_special.rs#L598-L614) without comparing their text. Check menu Paste and a copy left by a macro too. The trackers cover transferring a range between windows (dc-mlgfi, dc-hnxds) and replacing a local copy with text (dc-drsgm). Neither tracker or review index turned up this loss after the clipboard changed.
