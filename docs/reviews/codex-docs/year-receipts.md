# Specifying the usual number separators makes a paid account show 950 due

**High.** The year-end statement omits both payments even though the dates and amounts look right. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `83a144b5fc495421b2d542a5e0509e84bb842805`.

1. In a fresh folder put the released CLI on PATH. Install the release wheel as in `docs/guide/libraries/python.md`. Run [receipts.py](cases/bank86/receipts.py) with Python 3. It makes [bank.xlsx](cases/bank86/bank.xlsx) with three bank records. Two payments of 750 and 200 settle the 950 due by 31 December. The next 350 arrives in January.
2. The script uses the guide’s object model to call `TextToColumns` on A2:A4, starting the output at B2. Split at the vertical bar. Read Ref as Text, Paid on as day/month/year and Payment as General. In the first run specify the en-US defaults of a decimal point and thousands comma. In a new engine open the original and omit just those two arguments.
3. Run `dnacalc get py-explicit.xlsx C2 D6 D7 D8`, `dnacalc diff py-explicit.xlsx` and `dnacalc print py-explicit.xlsx --out explicit.pdf`. Repeat with py-default.xlsx and default.pdf.

| [Separators specified](cases/bank86/py-explicit.xlsx) | [Separators omitted](cases/bank86/py-default.xlsx) |
|---|---|
| ![All receipts total 1300 but 950 is still due](cases/bank86/py-explicit-crop.png) | ![Same payments and dates with zero due](cases/bank86/py-default-crop.png) |

**Observed** — Both calls succeed and C2.Text gives 2026-12-31 in both. With the separators, Value2 returns three strings. Without them it returns the date numbers 46387, 46307 and 46388. All three references, including 0012, survive both imports. SUM gives 1,300 both times. SUMIF for payments before 1 January 2027 gives **zero** with the separators and **950** without. Reopening and recalculating in full preserves the difference. All formulas pass diff.

**Expected** — Naming the current number separators should leave an explicitly requested date column usable as dates. The shared library guide describes dates as numbers of days. The object model instructions should warn about this interaction and suggest checking the type through Value2 before using a cutoff. Omitting both separators worked when the bank amounts used the current locale. The tracker entry dc-1g3je describes refusal of the arguments. Here the released method accepts them. [Excel behaviour is unchecked](excel-questions.md).

**Other languages** — Start each with bank.xlsx. Follow javascript.md and run [receipts.mjs](cases/bank86/receipts.mjs) with Node. In a .NET 10 console project add DnaCalc.Excel from the two release packages as in csharp.md, use [Receipts.cs](cases/bank86/Receipts.cs) as Program.cs and run `dotnet run`. For C follow c.md through the directory and environment steps, put the input and [receipts.c](cases/bank86/receipts.c) there and run `cc receipts.c $(pkg-config --cflags --libs dnacalc) -o receipts && ./receipts`.

**Reproduction** — 2/2 fresh installations per language. Each output matched its counterparts in all four languages byte for byte. Checked 18 PDFs and 54 formula matches including the inputs. In each of two Python runs of [orders.py](cases/bank86/orders.py), seven regions, six date orders and five ways of separating the date parts gave 630 numeric dates by default. Supplying either number separator alone or both together gave 1,890 text dates. All 2,520 amounts and references survived.
