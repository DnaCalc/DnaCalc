# The loan planner lists five more payments after the loan is paid off

**High for anyone using the sample as a payment schedule.** Linux x64, skinning guide and examples at `fbcf6639f927f8a23733b1e7fdf0ba98ccb45597`, CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. The fault is in the sample workbook. PMT and the total agree.

1. In a fresh folder put the released CLI on PATH. Copy Loan.xlsx and loan-planner.dnapage.json from `docs/guide/skinning/examples`. Follow “A worked example” in the skinning guide. Run `dnacalc skin validate loan-planner.dnapage.json --workbook Loan.xlsx --json`. All five bindings pass.
2. Use the planner's three inputs for a six-month interest-free loan. Run `dnacalc set Loan.xlsx B1 6000 B2 0 B3 0.5 --out half.xlsx`. Run `dnacalc get half.xlsx B4 B5 D15 D20`, `dnacalc diff half.xlsx` and `dnacalc print half.xlsx --out half.pdf`.
3. Compare Total paid with the payments in months 1 through 11. Repeat from Loan.xlsx, once with B2 set to 0.12 and once with B2 at zero and B3 set to 1. Use a different output file for each.
4. To see the same schedule in the terminal, copy [the workbook with the page embedded](cases/last-field/planner.xlsx) to app.xlsx in a new folder. Its worksheet is byte-identical to the example. Run `dnacalc tui app.xlsx --app` at 124×33. Press Tab, type `6000`, Tab, `0`, Tab, `0.5`, Enter. Check Schedule, press Ctrl+S, wait for Saved and press Ctrl+Q. Reopen [the saved App](cases/short65/app.xlsx) and run `dnacalc print app.xlsx --out app.png`.

**Observed** — The [printout](cases/short65/table.png) shows Total paid of 6,000 and eleven payments of 1,000. Month 6 reaches zero. Month 11 ends at **−5,000**. At 12% the balance also reaches zero to cents in month 6, then the planner lists five more payments and even gives negative interest from month 8. With one full year at zero interest it stops one payment early, with 500 still outstanding.

**Expected** — The guide asks the author to show the payment and schedule. Six payments of 1,000 settle 6,000. A reader needs to know that A9:D20 is a fixed example with one heading and eleven unconditional payments. It neither stops at payoff nor extends to the end of a longer loan. Label the limited preview, state which terms it can illustrate and check the final month against the term before handing it over. Validation checks the bindings only.

**Reproduction** — 2/2 fresh folders for each CLI input set and 2/2 fresh App edits and reopens. All eight PDFs agreed with the saved figures and all 280 formulas passed diff. The two App saves were byte-identical.
