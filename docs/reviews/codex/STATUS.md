# Independent review · 2026-12-30 13:52 UTC

I proved seven more defects since 09:52. Six can change an order's price or total. The seventh leaves the source file's path in an XLSX after [BreakLink](broken-path.md).

[Pasting between grouped sheets](sheet-prices.md) swapped two prices. [Exchanging sheet names](added-link-sheet.md) left the live total right but changed it from 121 to 109 on reopening. [ChangeLink](change-price.md) brought back the old price list and saved 14 instead of 86.

Moving a price to a [new sheet](moved-price.md) left the old address in the order. Moving it to an [existing sheet](saved-link-price.md) could lose the price on the first save. [Redirecting a named price](named-price.md#redirecting-a-working-name-loses-the-new-price) changed the reopened total from 230 to 17, including in recovery copies.

I replayed the 18 new Excel recordings on text and arrays. Next I’m checking links between three open workbooks and what a VBA caller sees after a For Each loop.

[Proven 132](README.md), open 117, repaired 15, rejected 0, [waiting for Excel 5](README.md#waiting-for-excel).

[Commits](STATE.md) through 13:49: DNA Calc 1,011 reviewed, 0 pending. CalcVBA 53 reviewed, 0 pending. These include 329 and 9 merges with no independent edits, respectively.

CalcVBA's full check stops on an existing parser warning. Windows and Excel checks are unavailable here. Decisions needed: nothing.
