# An unused share price makes a cash payment over the limit print as PAY 350

**High for a payment run.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `8c5e88cbc7b4ae23379049e4aad89fad3f7c1188`. No paste or edit is needed. All three requests are cash.

1. In a fresh folder put the Linux CLI on PATH. Copy [shares.xlsx](cases/cash73/shares.xlsx), [fixed.xlsx](cases/cash73/fixed.xlsx) and [check-shares.xlsx](cases/cash73/check-shares.xlsx) there. The Instruction column shows PAY and the requested amount. A conditional format replaces that with a red HOLD when the request exceeds the limit.
2. Follow sections 2 and 6 of `docs/guide/LINUX.md`. Run `dnacalc diff shares.xlsx --json`, `dnacalc recalc shares.xlsx --out again.xlsx --json` and `dnacalc print again.xlsx --out cash.pdf --json`. Read Gold’s instruction. Compare with `dnacalc print fixed.xlsx --out fixed.pdf`.
3. Run `dnacalc get check-shares.xlsx F2 --json` and `dnacalc print check-shares.xlsx --out check.pdf --json`. F2 contains the exact test used by the rule on D2.
4. Lower Blue’s limit too with `dnacalc set shares.xlsx C3 200 --out lower.xlsx --json`. Run `dnacalc print lower.xlsx --out lower.pdf`. Repeat on fixed.xlsx with different output names.

**Observed** — Both diff and recalc report zero refusals. All three formulas match. Print exits 0 and gives the first list below. With the same test in F2, get identifies a deferred function and print stops with exit 2. After lowering Blue’s limit the first list still says PAY for all 675. The second holds Gold and Blue, leaving 75 payable.

![The unused price lookup leaves PAY 350 beside a cash limit of 300](cases/cash73/shares.png)

![A fixed price in that branch restores HOLD for Gold](cases/cash73/fixed.png)

**Expected** — The rule is `=D2>IF(B2="Cash",C2,INDEX(STOCKHISTORY("MSFT",46000),2,2))`. For Gold the comparison is 350 against 300. If the rule cannot run, the person printing needs a refusal as promised in “A formula that DNA Calc cannot calculate” in `docs/user/README.md`. The known deferral of STOCKHISTORY (dc-fetch-f0tp) is explicit in a cell. Only the formatting rule fails silently. The Linux instructions should explain that the refusal counts cover formula cells and can miss a rule that decides what appears on paper. Putting the decision in a cell exposed the problem before printing.

**Controls** — [The prefixed function](cases/cash73/prefix.xlsx) also lost HOLD. Replacing only the unused price with [a division by zero](cases/cash73/error.xlsx) or 400 restored HOLD. The four `dnacalc text` listings were identical.

**Library checks** — Install the wheel as in python.md and run [batch.py](cases/cash73/batch.py) to make the files. With the four original lists present, install the npm package as in javascript.md and run [check.mjs](cases/cash73/check.mjs) with Node. In a fresh .NET 10 console project add DnaCalc.Excel from both local packages, copy in the same four lists, use [Check.cs](cases/cash73/Check.cs) as Program.cs and run `dotnet run`. Python reads the fill before saving. Node and C# lower Blue’s limit and read DisplayFormat.NumberFormat. All agree with the corresponding prints.

**Reproduction** — 2/2 independent folders and processes per route. Checked the saved rules, 40 single-page PDFs and 120 formula matches. The two PNG crops come from printing the originals with `--dpi 144`.
