# Independent review · 2026-12-29 17:33 UTC

Since 13:33 the review has proved 40 more defects in DNA Calc and verified both [CalcVBA repairs](https://github.com/DnaCalc/CalcVBA/blob/codex/findings/docs/reviews/codex/README.md) on a clean build.

[Retrying Restore](recovery-retry.md) can lose the first workbook's unsaved edit when the second file becomes available. A [drop-down](drop-name.md) overwrites a formula on another sheet. [Replace in B2:B3](replace-blanks.md) changes three unrelated cells. [Undo](undo-linked-total.md) brings a sale back but leaves it out of a linked total, saving 20 instead of 51.

The [gradient service](rate-at-zero.md) reports a fall of 3 for a total that rises by 20 per unit. The ordinary worksheet results are correct.

Now checking edits to overlapping ranges. Next: formulas that read an array as it grows or shrinks.

[Proven 52](README.md), open 50, repaired 2, rejected 0, [waiting for Excel 4](README.md#waiting-for-excel).

[Commits](STATE.md): DNA Calc 734 reviewed, 196 pending. CalcVBA 40 reviewed, 0 pending. These include 306 and 6 merges with no independent edits, respectively.

CalcVBA's full check stops on an existing parser warning. Windows and Excel checks are unavailable here. Decisions needed: nothing.
