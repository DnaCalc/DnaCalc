# A valid score of 712 costs more when FILTER feeds the rate function directly

**High — the same workbook saves two different quotes.** Documentation gap in `docs/guide/libraries/README.md` and the Python, C# and JavaScript guides at `2bba8acff03a48263a7ccfde45d34d29d8ed648e`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh directory install the published wheel and npm package as in the guides. Run [filtered.py](cases/filter-rate/filtered.py) with Python 3. The three codes have one score each. The program registers the guide's RATE_FOR and quotes 250,000 over 240 months.
2. For Blue compare E2, `=FILTER(B$2:B$4,A$2:A$4=D2)`, with F2, which passes the same FILTER directly to RATE_FOR. Column G uses F with an 11.5% fallback on error. H passes E to RATE_FOR. I uses INDEX to take the first result of FILTER.
3. Run [filtered.mjs](cases/filter-rate/filtered.mjs) with Node on the same filtered.xlsx. For C# start a fresh .NET 10 console project, add DnaCalc.Excel with the two local 0.3.1 packages as in `csharp.md`, copy filtered.xlsx beside it, use [Filtered.cs](cases/filter-rate/Filtered.cs) as Program.cs and run `dotnet run`.
4. Each program registers RATE_FOR before opening and recalculates in full. Use `dnacalc text filtered.xlsx`, then the same command on the other two files, to inspect the saved answers without recalculating.

| Saved Blue quote | E2 score | F2 rate | G2 with fallback | H2 via E2 | I2 via INDEX |
|---|---:|---:|---:|---:|---:|
| [Python](cases/filter-rate/filtered.xlsx) | 712 | #VALUE! | **2,666.07** | 2,289.67 | 2,289.67 |
| [C#](cases/filter-rate/cs-filtered.xlsx) | 712 | #VALUE! | **2,666.07** | 2,289.67 | 2,289.67 |
| [Node](cases/filter-rate/js-filtered.xlsx) | 712 | 9.25% | 2,289.67 | 2,289.67 | 2,289.67 |

**Observed** — Python and C# also reject Green's 715 and Red's 640. The fallback conceals the failure for Red because 11.5% is correct there. Python's last exception says `[[715.0]] is no float`. The score exists and is numeric in each case.

**Expected** — The common guide promises the same answers across languages. The example assigns 9.25% to 712. “A function of your own” should explain that even one FILTER match can reach a function as a two-dimensional array. Python's float and C#'s double parameters reject that input. The JavaScript comparison accepts this one-element array. This may be intentional conversion behavior. When exactly one match is required, check the count and pass its numeric value through a cell or INDEX before applying the rule.

**Reproduction** — 2/2 clean installations and processes in each language. Every saved file reopened with the same quotes. Each language's two files were byte-for-byte identical.
