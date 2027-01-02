# Board counts one visit for two cards

**A card with 11 birds shows 40.** The Board adds the 29 from another card because it treats the question mark in the first label as a wildcard. **To table** writes the same mistake into the worksheet. The results survive saving as XLSX, reopening and a full calculation.

## The Board counts three visits as four

Create two Excel tables on one worksheet, one below the other. Name A1:B4 `Tags` and A7:B10 `Visits`. Type `Tag` in both A1 and A7. Keep the question mark in A2 and A8.

| Row | A | B |
|---:|---|---|
| 1 | Tag | Stage |
| 2 | Finch? | New |
| 3 | FinchA | Seen |
| 4 | Owl | Seen |
| 7 | Tag | Birds |
| 8 | Finch? | 11 |
| 9 | FinchA | 29 |
| 10 | Owl | 7 |

1. Open the Board on `Tags`. Under **Figures → On each card**, use the offered **Sum of Birds**. The results are **40, 29, 7**. Each label appears once in each list, so the results should be **11, 29, 7**.
2. Press **To table** beside that figure. C2:C4 show the same three results. Save as XLSX, reopen, calculate fully and change B9 from 29 to 47. C2 changes from 40 to **58**. Only C3 should change.
3. In a fresh copy choose **Number of rows** instead. The cards and the saved column show **2, 1, 1** for the three visits. Replace `Finch?` with `FinchB` in both tables before starting and both figures are correct.

To check a result without using the offered figure, put `=SUM(IF(Visits[Tag]=A2,Visits[Birds],0))` and `=SUM(--(Visits[Tag]=A2))` outside the tables and fill down. These formulas compare labels directly. They gave 11 and 1 for the first row, including after the other count changed.

## Every number can look right until the next edit

Reading the Board's formula generator suggested testing labels containing wildcards. I modeled the distinction between matching a label and using it as a criterion. Before the native run, [TLC](cases/CardTags.tla) found two ways a total check could miss the problem. Use the labels below in **both** tables, with 11 birds on every visit.

| Labels in order | Visit counts | Sums | After changing the first visit to 47 |
|---|---|---|---|
| `Finch?`, `Finch~?`, `Owl` | 1, 1, 1 | 11, 11, 11 | **47, 47, 11** |
| `Finch~?`, `Finch*`, `Owl` | **0, 2, 1** | **0, 22, 11** | **0, 58, 11** |

Both sets start with three visits and 33 birds in total. The first even has the right number on each card. Its two Finch formulas read the same visit: the criterion `Finch~?` matches the literal `Finch?`. In the second set `Finch*` takes both visits and `Finch~?` takes neither. The native Board and saved table confirmed both predictions. The intended result after the edit is 47, 11, 11 in both cases.

I replayed all 960 starting combinations from the model in two worksheets saved by **To table**, one for each figure. In **888** combinations at least one card was wrong. In 48 of those, both grand totals were right. Of 2,880 single edits, 2,712 left a wrong result. In 48 edits every card had been right beforehand. These are counts over the six chosen labels, not an estimate of how often users see the fault.

The worksheet replay checked each edit and Undo for both figures, including 240 saves and reopens. Across 13,680 states, all 82,080 calculated readings agreed with either the model's prediction for the generated formula or the intended result for the direct comparison. Direct comparisons always assigned each visit to its own card. Using equality in the model passed all three properties and completion in 3,840 states.

## The Board offers a different test from the one that links the lists

The [Board guide](../../user/board.md#L125-L137) promises the number and sum of the rows belonging to each card. The [link check](../../../apps/dna-view-board/src/links.rs#L73-L99) uses XMATCH. The [Row panel's formula](../../../apps/dna-view-board/src/links.rs#L179-L188) tests equality. The [buttons](../../../apps/dna-view-board/src/figures.rs#L723-L734) instead offer [these criteria formulas](../../../apps/dna-view-board/src/links.rs#L121-L133) for a table:

```excel
=SUMIFS(Visits[Birds],Visits[Tag],[@Tag])
=COUNTIFS(Visits[Tag],[@Tag])
```

[To table](../../../apps/dna-view-board/src/figures.rs#L739-L754) sends the figure to [the column writer](../../../apps/dna-view-board/src/edits.rs#L122-L142). The saved C2 contains `SUMIFS(Visits[Birds],Visits[Tag],Tags[[#This Row],[Tag]])` and 40. The worksheet functions are doing what the generated formulas ask. Use the same equality test for the offered figures as for the linked rows. The generator already uses equality for a named list. Check plain ranges as well, since they share the table branch. Keep user-written criteria formulas unchanged.

This concerns the new [one-press figures](https://github.com/DnaCalc/DnaCalc/commit/7499463d81660c48f70c89503e536c2fd582fa1d), separate from the earlier [Board filter](board-filter.md). It is a DNA Calc contract, not a claim about an Excel Board feature.

## Run the checks

```sh
bash docs/reviews/codex/cases/board.sh tags target/board-tags
```

On clean isolated Linux master `92c2d5a0feafcd35ac27a8bb86f9211e8ebddd35`, the [native case](cases/card-tags.rs) failed only its last comparison. Five of eight figures differed from the intended results, including one that differed only after the edit. It runs the Board's list discovery, offer generator, figure handler and To table handler against the real workbook service. Two existing list and figure tests passed. No browser, physical clicks or live Excel. With the other table directly to the right in the same rows, the cards still differed but To table refused the shift. The reproduction above avoids that separate restriction.

For [TLC 2.19](README.md#calculation-progress-and-parallel-results), set `TLA2TOOLS_JAR` to the absolute jar path. The first three runs should fail, one per property. The last run checks equality in the model only. The model covers six labels, distinct cards, one visit each, two initial counts and a single change to 47.

```sh
mkdir -p target/card-trace
cp docs/reviews/codex/cases/CardTags.{tla,cfg} target/card-trace/
cd target/card-trace
for check in Assigned Stable Totals; do
    sed "s/^INVARIANTS .*/INVARIANT $check/" CardTags.cfg > "$check.cfg"
    java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -config "$check.cfg" CardTags.tla
done
sed 's/Criteria = TRUE/Criteria = FALSE/' CardTags.cfg > Equality.cfg
java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -config Equality.cfg CardTags.tla
```
