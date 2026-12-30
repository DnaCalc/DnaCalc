# A macro copies Chart Title from a chart headed Revenue

**Open · 2026-12-30 · DNA Calc**

The chart and the macro agree on which cell supplies the title. If the file has no saved copy of the title text, `ChartTitle.Text` gives **Chart Title** instead of the heading. A report that copies this text to a worksheet saves the wrong label. No rows move and no link changes, unlike the [chart linked after an insertion](chart-label.md).

## Change only the saved copy of the text

Run the [XLSX generator](cases/title-reader.py) and [macro comparison](cases/title-reader.rs) from the DnaCalc root with Bash, uv, Rust and jq. Use a new directory for the files.

```sh
out=$(mktemp -d)
uv run --no-project --with xlsxwriter==3.3.7 python docs/reviews/codex/cases/title-reader.py "$out"
bash docs/reviews/codex/cases/macros.sh title-reader.rs "$out/build" "$out"
```

1. Plot East 12 and West 37 on Data. Link the chart title to `=Data!$C$1`, which contains Sales. In one file give the writer Sales as the cached title. In the other leave it out. The generator checks that the only difference under `xl/` is one point versus zero in the title's string cache.
2. Open each file and rebuild. Compare the chart view with `ChartTitle.Formula` and `ChartTitle.Text`. Copy `Text` into E1.
3. Change C1 to Revenue and repeat. Save a new XLSX copy and repeat after reopening it.

| When | C1 and chart view | Text copied to E1, cached | Text copied to E1, empty cache |
|---|---|---|---|
| Open | Sales | Sales | Chart Title |
| Edit and rebuild | Revenue | Revenue | Chart Title |
| Reopen and rebuild | Revenue | Revenue | Chart Title |

Both files should give the current C1 text at each step. The [object model](../../architecture/OBJECT_MODEL.md#L508-L518) says that the view and the macro read the linked cell's present text. The [existing round-trip test](../../../crates/calc-host/tests/round_trip.rs#L32736-L32754) explicitly supports a title with a formula and no cached text. The control keeps working even after its cached Sales is out of date.

The interpreter and JIT both gave the table on clean isolated master `2bba8acff03a48263a7ccfde45d34d29d8ed648e`, Linux x86-64, Rust 1.94.1, default host settings. All 12 reads gave the correct formula. The final assertion reports six wrong results. In the four saved files I checked the worksheet XML and strings before any reopening macro could change E1: C1 was Revenue, E1 matched the edit row above and the chart still pointed to C1. The code runs separately in memory. No file contains a VBA project. No random inputs or Excel run. I found no earlier report in the trackers or reviews.

## The two readers choose different defaults

**Hypothesis:** the loader reads the [link and cache separately](../../../crates/calc-doc/src/load/chart.rs#L1239-L1245). With no text it leaves [the title absent](../../../crates/calc-doc/src/load/chart.rs#L1323-L1327). The [chart view](../../../crates/calc-host/src/chart.rs#L1136) still [tries the link first](../../../crates/calc-host/src/chart.rs#L1333-L1342). The [macro reader](../../../crates/calc-host/src/automation/report_draw.rs#L941-L962) takes that path only when it already has text, otherwise it looks for an automatic title. Check the other ways a macro can read the same letters, including `Characters.Text` and `TextFrame2.TextRange.Text`.
