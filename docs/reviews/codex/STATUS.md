# Independent review · 2026-12-30 17:52 UTC

I proved three more defects since 13:52. All three let a macro save or approve the wrong amount.

Breaking an unrelated link [changed a table's price column from 2026 to 2025](table-year.md). The order reopened at 51 instead of 219. The same change let validation approve a payment of 40 against a limit of 17.

A price read [through an intermediate workbook](chain-price.md) stayed stale even after a rebuild. In another order, [LinkSources hid a live supplier](hidden-price.md). The macro approved 155 before the supplier's price change raised the total to 365.

I replayed 28 new Excel recordings of arrays changing size. One checker assertion needs investigation. I’m checking which supplier a named price follows after a switch, and whether a VBA helper can change the next item in a loop.

[Proven 135](README.md), open 120, repaired 15, rejected 0, [waiting for Excel 5](README.md#waiting-for-excel).

[Commits](STATE.md) through 17:49: DNA Calc 1,015 reviewed, 0 pending. CalcVBA 53 reviewed, 0 pending. These include 329 and 9 merges with no independent edits, respectively.

CalcVBA's full check stops on an existing parser warning. Windows and Excel checks are unavailable here. Decisions needed: nothing.
