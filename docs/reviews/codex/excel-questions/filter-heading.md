# Does Sort A to Z keep the filter heading and the new direction?

Use Excel for Windows, Automatic, on a plain worksheet range with filter arrows. Do not make a table. Record the build, region, selection and active cell. Use the ribbon's quick sort for each step, not the arrow on the heading. Record any prompt, refusal or change of selection before proceeding.

1. In A1:B3 enter `Site, Count`, `Ash, 11`, `Bay, 29`, one pair per row. Enter `=SUBTOTAL(109,B2:B3)` in D1 and `=SUM(B2:B3)` in E1. Filter A1:B3 to show only Ash.
2. Select exactly A1:B3 with A1 active. Sort A to Z. Which cells now carry the arrows? Record all three rows, visibility and both results. Undo, redo, save and reopen. Repeat on a fresh copy with only A1 selected.
3. In a fresh workbook enter `Site, Count`, `Woods, 29`, `Pond, 53`, `Vale, 11` in A1:B4. Enter `=B2+0` in F1. Filter to show Woods and Vale. Select only A1 and sort Z to A. Does the arrow record descending even though no rows move?
4. Select exactly A1:B4 with A1 active. Sort A to Z. Record the arrow direction, row order and F1. Save a copy. Without edits select A1 and choose Reapply. Record the same three observations. Repeat Reapply on the saved copy after reopening. What direction was stored in `sortCondition`?
5. Repeat from step 3 with just A1 selected for the ascending sort. Try A2:B4 with A2 active separately. If a dialog appears, keep its default and any explicit choice separate.

[DNA Calc results](../filter-heading.md)
