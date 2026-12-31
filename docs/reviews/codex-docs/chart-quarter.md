# South’s annual report silently drops a quarter the worksheet says it cannot calculate

**High for reports made from a chart.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides and sample at `416aede2009f95859df2640ae78ddcfd5d7de0b6`.

1. In a fresh folder put the Linux CLI on PATH. Copy `chart-button.xlsm` from `apps/dna-calc-preview/tests/fixtures`. Its README says each press shows the next region. Run `dnacalc run chart-button.xlsm --macro Module1.ShowNextRegion --macro-level guarded --out South.xlsm` as in section 3 of `docs/guide/LINUX.md`. The chart now shows South, row 5.
2. Install the released wheel following `docs/guide/libraries/python.md`. Run [sales.py](cases/region57/sales.py) with Python 3. It totals B5:E5 in F5 and reads the same four quarters through the chart’s first series. It writes that row to a new workbook and totals it there. The first trial uses the original figures. The second substitutes the guide’s unavailable STOCKHISTORY example for the first quarter. A third takes one closing price times 100. No external data is needed.
3. Run `dnacalc get missing.xlsm B5 F5 --json`, then `dnacalc text py-missing.xlsx`, `dnacalc diff py-missing.xlsx` and `dnacalc print py-missing.xlsx --out year.pdf`. Compare the [annual report](cases/region57/py-missing.xlsx) with the [original sales](cases/region57/py-original.xlsx) and with py-blank.xlsx.
4. For Node, install the npm archive as in javascript.md and run [sales.mjs](cases/region57/sales.mjs) beside the six .xlsm trials made by Python. For C# put the trials in a new .NET 10 console project with DnaCalc.Excel and both local packages as in csharp.md. Use [Sales.cs](cases/region57/Sales.cs) as Program.cs and run `dotnet run`. Check the js and cs files in the same way.

| First quarter | Worksheet year | First chart value | Printed year |
|---|---:|---:|---:|
| Original 9,800 | 47,700 | 9,800 | 47,700 |
| Unavailable calculation, either formula | Refused | Empty | **37,900** |
| Genuinely empty | 37,900 | Empty | 37,900 |
| Zero | 37,900 | 0 | 37,900 |

**Observed** — The source refuses both B5 and F5 even after full calculation. Python’s Range.Value2 also refuses the row. The chart points to the correct range, but Series.Values succeeds with None or null at the start. Direct SUM in Python and Node gives 37,900. Each language saves a report identical down to the last byte to the one from a genuinely blank quarter. The only formula passes diff. A separate #N/A trial preserved the error in Python and Node. In C# the error became an integer as in [the missing price case](error-credit.md).

**Expected** — The user introduction says a refusal never appears as an ordinary number. The library guides distinguish Unsupported from an empty cell. A report writer needs the same distinction when reading back the sample’s chart, or a refusal to return the series. The object model sections should warn that this read can drop a failed calculation. Check the worksheet cells for Unsupported before exporting the series. There is no basis for quoting a full year from these three quarters.

**Reproduction** — 2/2 fresh folders with separate local installations and processes in all three languages. Checked all 36 reports by reopening, recalculating, comparing saved formulas and reading the printed figures. The original macro cycled through South, East, West and North correctly.

**C check** — Follow the unpack, directory and export commands in `docs/guide/libraries/c.md`. Put [sales.c](cases/region57/sales.c) and the six .xlsm trials from step 2 in the unpacked directory. Run `cc sales.c $(pkg-config --cflags --libs dnacalc) -o sales && ./sales`. In 2/2 fresh extractions, dna_get on B5 returned state 4 (DNA_UNSUPPORTED) in trials 2 and 3. The chart’s Values returned kind 0 and state 0, exactly as for the blank in trial 5. The distinction is already gone before calling SUM. The #N/A trial retained an error.
