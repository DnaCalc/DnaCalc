# Menu Paste skips a new table and moves old prices between workbooks

**Open · 2026-12-30 · DNA Calc Classic**

Copy a one-cell table containing 7 after cutting two prices in a different workbook. **Ctrl+V enters 7. Menu Paste clears the two prices from the other workbook and overwrites a formula here.** Both files keep the changes on reopening.

## Only the way of asking for Paste changes

1. Open two blank workbooks in separate windows of one application. Put 17 and 29 in A1:A2 of the first. Put `=8*5` in B2 and `=SUM(B1:B3)` in B4 of the second.
2. Cut A1:A2 in the first. In another program copy a one-cell **table** containing 7. Select B1 in the second workbook.
3. Choose Paste from the cell menu. Save both as XLSX and reopen. Repeat from fresh workbooks with Ctrl+V instead.

| Route | First A1:A2 | Second B1 | Second B2 | Second B4 |
|---|---|---:|---|---:|
| Menu, omit the Cut | 17, 29 | 7 | `=8*5` | 47 |
| Ctrl+V after Cut | 17, 29 | 7 | `=8*5` | 47 |
| Menu after Cut | Both empty | 17 | 29, formula gone | **46** |

[Menu Paste reads the clipboard when a reader is available and then works like Ctrl+V](../../../apps/dna-kit/src/system_clipboard.rs#L134-L151). The [existing menu test](../../../apps/dna-shell/tests/system_clipboard.rs#L533-L550) expects the external table. The reader was available in both menu trials. Classic requested the table only in the first. This is separate from [mistaking new plain text for a Cut](old-cut.md), where the clipboard **was** read. The table here is that case's passing control.

## Reproduce

```sh
CASE=menu_price CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/old-cut.sh
```

The [case](cases/old-cut.sh#L48-L80) uses the native Classic page, the [menu command](../../../apps/dna-calc-preview/tests/smoke/cases.rs#L11636) and two workbook windows. It supplies the decoded table at the clipboard bridge, without a browser, OS clipboard or Excel. On clean isolated master `879c2d2fa429af7ffff62036539b35777ab9f153`, Linux x86-64, Rust 1.94.1, defaults, no random inputs, all 23 existing clipboard tests passed. Only the last comparison above failed.

In eight further pairs, the new row contained 7 and 9, as a table or tab-separated text. Varied Copy or Cut and an extra switch back to the first workbook and back again. Ctrl+V always gave 56 for `=SUM(B1:C3)`. Menu Paste never requested the new row and always gave 46. Each workbook's Undo restored its own changes. Redo brought them back.

## Where to look

**Hypothesis:** the [other window's mark](../../../apps/dna-kit/src/paste_special.rs#L243-L269) leaves this page with an internal selection and no record of writing the clipboard itself. The [menu command](../../../apps/dna-kit/src/paste_special.rs#L836-L862) then skips the read and goes straight to the workbook operation. Check the ribbon button and a macro's pending copy too. The trackers cover transfers (dc-mlgfi, dc-hnxds) and navigation while waiting for the clipboard (dc-971p.74). Neither tracker or review index turned up the skipped read.
