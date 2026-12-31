# A German score of 640 reaches the C# loan function as 64,000 and earns the lower rate

**High for loan quotes.** The same workbook gives different payments in three languages. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides in `docs/guide/libraries` at `8329dced3bab40bb999957d547e3484aab89471e`.

1. Install the released Python wheel in a fresh folder following python.md. Run [scores.py](cases/scores34/scores.py) with Python 3. Use the guide’s de-DE setting and the RATE_FOR example with 250,000 over 240 months. A score of 700 or more gets 9.25%. Lower scores get 11.5%.
2. Check A2:H4. The numbers 640, 700 and 712 are exported to text with `=TEXT(A2,"0,00")` and read back with VALUE in column C. Column E uses the rate from the text in B. Compare it with the three payments using VALUE, the original number and a plain IF. Repeat under en-US with `0.00`.
3. Install the release npm package as in javascript.md and run [scores.mjs](cases/scores34/scores.mjs) with Node beside the two Python files py-de-DE.xlsx and py-en-US.xlsx. Use those same workbooks in a new .NET 10 console project with the release DnaCalc.Excel package as in csharp.md. Run `dotnet run` with [Program.cs](cases/scores34/Program.cs). It also lists the distinct numbers received by the C# function.
4. Compare the saved D and E columns with F through H using `dnacalc text cs-de-DE.xlsx`, then the js- and py- files. Use text because reopening in a process without RATE_FOR can change the results. CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

| Text from the worksheet | [C#](cases/scores34/cs-de-DE.xlsx) | [JavaScript](cases/scores34/js-de-DE.xlsx) | [Python](cases/scores34/py-de-DE.xlsx) | All three numeric checks |
|---|---:|---:|---:|---:|
| 640,00 | **2,289.67** | 2,666.07 | #VALUE! | 2,666.07 |
| 700,00 | 2,289.67 | **2,666.07** | #VALUE! | 2,289.67 |
| 712,00 | 2,289.67 | **2,666.07** | #VALUE! | 2,289.67 |

**Observed** — C# received 64000, 70000 and 71200 from the three strings, giving the lower rate to everyone. JavaScript’s comparison put everyone on the higher rate. Python’s float parameter failed conversion. All three agreed on the numeric scores, on VALUE of the German text and on all the US controls. Even setting LANG to de_DE.UTF-8 for the C# process left the result unchanged.

**Expected** — The shared guide describes the locale used by TEXT and VALUE. The language guides describe how the parameters convert cell values. Readers combining these examples need to know that the engine locale does not make the custom functions interpret localized text the way VALUE does. Use the original numeric score or apply VALUE before passing a text field to RATE_FOR. A valid score changes the quote by 376.41 a month here. There are no missing scores or failed lookups.

**Reproduction** — 3/3 fresh installations and processes per language, including two runs with C# input logging. Checked the worksheet XML for all 54 quotes and 162 control payments in 18 saved files.
