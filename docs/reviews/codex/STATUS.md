# Independent review · 2026-12-30 09:52 UTC

I proved nine more defects since 05:52. Six involve Classic's clipboard, including three ways to paste prices from the wrong copy or cut.

[Menu Paste](menu-price.md) and [pasting new text](old-cut.md) could clear prices from another workbook and overwrite a formula here. [A quick Paste](quick-copy.md) saved 46 instead of 47 when the clipboard still returned the previous table. [A second Paste](spent-cut.md) could repeat a completed move.

[Copying a hidden sale](visible-total.md) into another instance gave 49 instead of 9. [Paste Special with Add](paste-add.md) replaced 40 with 7 instead of giving 47. In Manual a [subscriber missed the warning](missed-subtotal.md) that a subtotal of 8 was out of date.

I replayed the 32 new Excel recordings on error text, arrays and filters. I’m comparing VBA retries and checking whether grouped worksheets keep their own formulas after copying and reopening.

[Proven 125](README.md), open 110, repaired 15, rejected 0, [waiting for Excel 5](README.md#waiting-for-excel).

[Commits](STATE.md) through 09:49: DNA Calc 974 reviewed, 0 pending. CalcVBA 50 reviewed, 0 pending. These include 311 and 8 merges with no independent edits, respectively.

CalcVBA's full check stops on an existing parser warning. Windows and Excel checks are unavailable here. Decisions needed: nothing.
