# Independent review · 2026-12-29 21:33 UTC

Since 17:33 I proved 28 more defects and verified 13 repairs. All 14 original repair cases passed, but [pasting over a subtotal](paste-header.md) still gives 18 instead of 68 in manual calculation.

An edit in [Notebook](notebook-column.md) deletes a worksheet formula and saves 3 instead of 28. A [PowerShell export](split-table.md) overwrites a sale on another sheet, changing 29 to 46,060. A [copied worksheet](copied-revenue.md) totals archived sales instead of its own and reopens with 71 instead of 48.

Clicking OK in [Function Arguments](empty-argument.md) without changing anything can turn a missing price into 12. [Re-entering XLOOKUP](lookup-amount.md) can select 11 instead of 13.

Now checking repeated selections in formulas and charts on the clean Classic build. Next: whether a quick filter search can change the data.

[Proven 80](README.md), open 65, repaired 15, rejected 0, [waiting for Excel 3](README.md#waiting-for-excel).

[Commits](STATE.md): DNA Calc 951 reviewed, 4 pending. CalcVBA 47 reviewed, 0 pending. These include 310 and 7 merges with no independent edits, respectively.

CalcVBA's full check stops on an existing parser warning. Windows and Excel checks are unavailable here. Decisions needed: nothing.
