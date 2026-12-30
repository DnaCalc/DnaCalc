# Copying visible sales to another program adds a hidden amount

**Open · 2026-12-30 · DNA Calc Classic**

Classic sends **2, 40 and 7** as text when the sheet shows only 2 and 7. A separate worksheet receiving that text totals **49 instead of 9**. Choosing **Visible cells only** before Copy gives 9.

## Three amounts and one hidden row

1. Enter 2, 40 and 7 down A1:A3. Select A2 and press Ctrl+9 to hide row 2.
2. Select A1:A3 and press Ctrl+C. Take the plain text of the copy into an independent instance with no internal copy. Paste at C1 and enter `=SUM(C1:C3)` in C4.
3. Compare with the same range before hiding the row and with Alt+; (Visible cells only) before Ctrl+C after hiding it.

| Copy | Lines sent | Receiving total | Expected total |
|---|---|---:|---:|
| All rows shown | 2, 40, 7 | 49 | 49 |
| Row 2 hidden, Visible cells only | 2, 7 | 9 | 9 |
| Row 2 hidden, ordinary Copy | 2, 40, 7 | **49** | **9** |

Microsoft's [Windows instructions, under Copy visible cells only](https://support.microsoft.com/en-us/excel/move-or-copy-cells-rows-and-columns), say: “When you copy or paste hidden or filtered data to another application or another instance of Excel, only visible cells are copied.” Within the workbook, [the default copy includes hidden cells](https://support.microsoft.com/en-us/excel/copy-visible-cells-only). Keep the two cases separate.

## Reproduce

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/visible-total.sh
```

The [case](cases/visible-total.sh) uses Classic's [native clipboard test](../../../apps/dna-shell/tests/system_clipboard.rs#L16-L54). It takes the actual text offered to the clipboard bridge and delivers it to a second page's paste event. Each page has its own workbook service. This checks the exported text and the receiving calculation, without the operating system clipboard, a browser or live Excel.

On clean isolated master `ddf86ae385996a191b709da1f90e6f698a272989`, Linux x86-64, Rust 1.94.1, blank books, default calculation and no random inputs, the final assertion failed with 49. The 23 existing clipboard tests passed.

In a separate three-by-three range with formulas, both text and table rows contained all nine amounts after hiding a row, filtering out a row, hiding a column or combining either row change with a hidden column. All five cases repeated after saving and reopening XLSX. With a row and column removed, the export totaled 237 instead of 58. All 12 explicit visible selections and both ordinary copies with everything shown agreed. The internal paste followed the selected cells in all 24 trials.

## Where to look

**Hypothesis:** [Copy](../../../apps/dna-kit/src/paste_special.rs#L273-L310) passes the same areas to the workbook and to [the text reader](../../../apps/dna-kit/src/system_clipboard.rs#L307-L373). That reader builds rows and columns from the selection without consulting visibility. [The page](../../../apps/dna-calc-preview/src/system_clipboard.rs#L51-L67) uses those rows for the HTML table too. Check whole-column exports and collapsed outlines. The [visible selection tests](../../../apps/dna-shell/tests/session.rs#L2245-L2353) exercise Alt+; separately. The trackers and reviews covered general clipboard support (dc-drsgm) and Windows checks, but I found no prior report of the extra amounts.
