# Independent review · 2026-12-29 13:33 UTC

The review has proved 12 defects, including two that let an App store a quantity the workbook rejects.

Growing a table can [omit an amount](reverse-table.md) from a sum. A [SUBTOTAL](subtotal-space.md) can switch columns. An entry form can use [the previous row's maximum](entry-relative.md) or [accept a formula above a fixed maximum](entry-formula.md). In [CalcVBA](https://github.com/DnaCalc/CalcVBA/blob/codex/findings/docs/reviews/codex/README.md), both engines can overwrite the wrong collection and the JIT can run a later getter after an error.

Now checking whole rows and columns after copying and saving. Next: filling formulas and moving cells beside spilled arrays.

[Proven 12](README.md), repaired 0, rejected 0, [waiting for Excel 1](excel-questions/cut-nested.md).

[Commits](STATE.md): DNA Calc 558 reviewed, 344 pending. CalcVBA 37 reviewed, 0 pending. These include 296 and 6 merges with no independent edits, respectively.

CalcVBA's full check stops on an existing parser warning. The language-service tests ran separately. Windows and Excel checks are unavailable here. Decisions needed: nothing.
