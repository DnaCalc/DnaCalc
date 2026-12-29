# Copying a reopened worksheet puts a rectangle in front of a chart

**Open · 2026-12-29 · DNA Calc**

A worksheet has a chart on top of a rectangle of the same size. Duplicate the sheet after opening the file and the rectangle is now on top. The copy can hide the chart. Saving and reopening keeps the reversed order. The original sheet stays correct.

## Reproduce

1. In a blank workbook put 5 and 12 in A1 and A2. Add a rectangle, then a chart of A1:A2 at exactly the same place and size.
2. Save as XLSX, close and reopen. Duplicate the sheet with `w.Copy After:=w`. Read the two names in each sheet's `Shapes` collection in order.
3. Save both sheets as a new XLSX and reopen. Repeat the readings. As a control, copy the original before the first save.

From DnaCalc with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh copy-layers
```

The [macro](cases/copy-layers.txt) uses the [ordinary workbook driver](cases/macros.sh). Tested on clean isolated master `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, Linux, en-US, automatic calculation, both interpreter and JIT requests.

| When the copy is made | Original, back to front | Duplicate, back to front |
|---|---|---|
| Before saving | Rectangle 1, Chart 2 | Rectangle 1, Chart 2 |
| After opening the XLSX | Rectangle 1, Chart 2 | Chart 2, Rectangle 1 |
| That pair saved and reopened | Rectangle 1, Chart 2 | Chart 2, Rectangle 1 |

**Expected:** the duplicate keeps the source order in both cases. Reopening changed neither the source order nor the requested operation. [Microsoft documents the order of Shapes](https://learn.microsoft.com/en-us/office/vba/api/excel.shape.zorderposition), with the last item at the front. The [recording](../../../crates/calc-host-vba/tests/fixtures/real-macros-14/excel.tsv) under `made` and `opened` also shows the shared order. No live Excel or screen test.

I followed the worksheet relationships in the saved `second.xlsx`. `xl/drawings/dnaDrawing.xml` lists the rectangle then the chart. `xl/drawings/dnaDrawing2.xml` lists the chart then the rectangle. Their start and end coordinates are identical. Each chart refers to A1:A2 on its own sheet. The object order changed in the file itself. To inspect that copy set `DNACALC_ANSWERS` to an existing absolute output directory and `DNACALC_SAVED` to `second.xlsx` for the command above.

## Where to look

`crates/calc-host/src/shapes.rs:731–775` combines layers read from a file with the order set in the session. The copy in `crates/calc-host/src/sheet_copy.rs:452–464` transfers that combined order only when the session's `stacking` list is nonempty. `crates/calc-doc/src/save/chart/create.rs:1383–1398` skips reordering for an empty list. The likely missing case is a source whose order comes only from the file.

Across 24 variants with charts, rectangles, buttons and ovals, nine changed order during copying or reopening. All nine copied a reopened sheet. Check controls in particular: one button changed position only on saving the copy. The adjacent chart, drawing and workbook tests passed with their existing exceptions. Found while reviewing `e04089867`. No duplicate found in earlier reviews or the tracker. dc-eh8n4 concerns the ZOrder command. This example never calls it.
