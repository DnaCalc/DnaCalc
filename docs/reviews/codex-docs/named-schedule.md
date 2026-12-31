# The validated loan App loses its schedule when the range has a name

**Dead end for a terminal App author.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, skinning guide at `0534775bedf796b5afb47e639b531693aaef93b3`.

1. Start in a fresh folder with the released CLI on PATH. Use [terms.xlsx](cases/schedule/terms.xlsx), the guide's Loan.xlsx with a workbook name and three check formulas added. Run `dnacalc text terms.xlsx` to see that Instalments refers to Loan!$A$9:$D$20. Run `dnacalc get terms.xlsx H1 H2 H3`.
2. Follow “Bind cells” in `docs/guide/skinning/index.html`. Run `dnacalc skin bind terms.xlsx Instalments --out bound.xlsx`. Compare the pair with the Schedule part's rows binding in [byname.json](cases/schedule/byname.json). Run `dnacalc skin validate byname.json --workbook bound.xlsx`.
3. Use [byname.xlsx](cases/schedule/byname.xlsx), which has this page embedded. Run `dnacalc skin validate byname.json --workbook byname.xlsx` and `dnacalc tui byname.xlsx --app` at 120×30. Look under Schedule. Press Ctrl+Q.
4. Repeat with [byaddress.xlsx](cases/schedule/byaddress.xlsx) and [byaddress.json](cases/schedule/byaddress.json). The sole change in the page is the binding pair for Schedule. For both checks together run `python3 show12.py` with [show12.py](cases/schedule/show12.py), both embedded books, both JSON files and pexpect installed.

**Observed** — The name binds successfully. Both pages pass all five binding checks. By name, Schedule reads **Source missing**. By address it displays Month, Payment, Interest, Balance and the instalments. Both show the same payment of 1073.643246. H1 counts 12 rows through the name. H2 using the name and H3 using B9:B20 both total 11,810.08. All 38 formulas match in both files.

**Expected** — The guide accepts defined names and ranges as sources and recommends checking every binding against the workbook. An author can reasonably expect this rectangular named range to supply the same rows. Explain that passing validation confirms the anchor and address agree, but the terminal table can still need the direct range pair. The worksheet name itself works.

**Reproduction** — 2/2 independent fresh folders per binding, plus two more paired checks after removing creator metadata. Each terminal exited normally. Desktop and browser unchecked.
