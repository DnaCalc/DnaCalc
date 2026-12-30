# A second Paste duplicates a price already moved to another workbook

**Open · 2026-12-30 · DNA Calc Classic · text-only clipboard**

Cut 17 from one workbook and paste it into another. With the clipboard unchanged, press Ctrl+V at the next cell. When the clipboard supplies only text, Classic **writes 17 again over a formula and saves 34 instead of 57**. The first move was correct.

## One Cut and two pastes

1. In two windows of one application put 17 and 29 in the first workbook's A1:A2. Put `=8*5` in the second workbook's B2 and `=SUM(B1:B3)` in B4.
2. Cut **A1 alone**. In the second window paste at B1. The first A1 empties, B1 holds 17 and B4 shows 57. The Cut mark is gone.
3. Without copying anything, select B2 and paste again. Save and reopen both XLSX files.

| Clipboard data returned both times | Second Paste | Reopened B2 | B4 |
|---|---|---|---:|
| Classic's table with its copy number | Refused | `=8*5` | 57 |
| Classic's exact text `17\r\n` | Accepted | 17, formula gone | **34** |

[Classic's own test](../../../apps/dna-shell/tests/system_clipboard.rs#L127-L143) requires a spent Cut to refuse the old text, but accept different text. The [earlier repair](https://github.com/DnaCalc/DnaCalc/commit/4e772abc14) and dc-drsgm cover the same window. In twelve further trials with Ctrl+V or menu Paste, the same window refused both repeats. The other window refused the table but entered the repeated text. Both accepted new text `7` correctly. Unlike [old-cut](old-cut.md), there was no pending Cut on the second Paste and no new input.

## Reproduce

```sh
CASE=spent_cut CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/old-cut.sh
```

The [case](cases/old-cut.sh#L98-L142) returns the page's own output twice at the native clipboard bridge. On clean isolated master `879c2d2fa429af7ffff62036539b35777ab9f153`, Linux x86-64, Rust 1.94.1, defaults, no random inputs, the final assertion failed on the text repeat. All 23 existing clipboard tests passed. The [page accepts plain text without a table](../../../apps/dna-calc-preview/src/system_clipboard.rs#L39-L48) and the [menu reader can return text alone](../../../apps/dna-formula-ui/src/clipboard.rs#L57-L65). No browser, OS clipboard or Excel tested. A clipboard that keeps returning the tagged table avoids this loss.

## Where to look

**Hypothesis:** the [receiving window](../../../apps/dna-kit/src/paste_special.rs#L255-L269) remembers the other page's copy number but has no record of its text. The [table check](../../../apps/dna-kit/src/paste_special.rs#L513-L535) recognises a spent Cut by number. The [text check](../../../apps/dna-kit/src/paste_special.rs#L541-L556) can no longer match it once the mark ends. Check a third window and a switch from a table to plain text between pastes. I found no report of the two-window repeat in either tracker or review index.
