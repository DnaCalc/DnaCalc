# Apply accepts a loan 75,000 above the limit and rejects a loan within it

**High — two Stop rules fail to prevent an invalid agreement.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `ad16559e5643925bab657f9d831cab684c4ffb35`. Tested the released terminal App.

1. In a fresh folder put the released CLI on PATH and copy [limit.xlsx](cases/loan-limit/limit.xlsx) and [limit.json](cases/loan-limit/limit.json) there. The skinning guide's loan planner uses batched input. The starting loan is 200,000 over 30 years. B1 (loan) and B3 (years) each have the same custom Stop rule, `=$B$1<=10000*$B$3`. F1 shows the result of that test.
2. Run `dnacalc skin validate limit.json --workbook limit.xlsx`. All five bindings pass. Copy limit.xlsx to over.xlsx and run `dnacalc tui over.xlsx --app` in a 120×30 terminal.
3. Press Tab to reach Loan. Type `275000`, press Down twice to reach Years, type `20` and press Enter. Check both stars. Press End, Shift+Tab and Enter to Apply. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Run `dnacalc get over.xlsx B1 B3 B4 F1 --json` and `dnacalc diff over.xlsx`. Check the same entries outside the App with `dnacalc set limit.xlsx B1 275000 B3 20 --out check.xlsx --json`. Repeat with B3 first.
5. Repeat on fresh copies with the pairs below. Alternatively run [limit14.py](cases/loan-limit/limit14.py) with Python 3 and pexpect beside the two starting files. It uses a fresh copy and terminal per row, reads the saved cells and rules, and tries each pair in both orders with set.

| Loan | Years | Permitted maximum | App result |
|---:|---:|---:|---|
| 275,000 | 20 | 200,000 | [Saved both edits](cases/loan-limit/over.xlsx) without warning |
| 125,000 | 15 | 150,000 | Validation warning, kept 200,000 and 30 |
| 250,000 | 25 | 250,000 | Saved both edits |
| 350,000 | 30 | 300,000 | Validation warning, kept 200,000 and 30 |

**Observed** — The first saved file shows a payment of 1,814.88 and FALSE in F1. Both validation rules are still present. Both report False through Range.Validation.Value. All 36 formulas pass diff. The CLI refuses the first pair in either order and writes no file. It accepts 125,000 followed by 15.

**Expected** — The skinning guide says Apply writes all drafts as one change. Check the two numbers together. The results are consistent with checking 275,000 against the old 30 years and 20 years against the old 200,000. The same reasoning explains why 15 years fails even with the proposed 125,000. Until this is clear in the guide, authors should include a formula that checks the final pair and show its result before anyone uses the quote. Both inputs here are existing cells, with absolute references and plain numeric entries. No table or row insertion is involved.

**Reproduction** — 2/2 fresh folders with independently prepared workbooks, eight App sessions and sixteen CLI attempts. Reversing the field entry order in a further example made no difference. In 2/2 additional pairs, pasting three lines of terminal text into B1 on the grid (amount, 0.05, years) also accepted the first pair and refused the second. Desktop and browser unchecked.

## The App offers only the old depot’s products and accepts one at the new depot

Same Linux release, guides at `e7eda5eba4ecb56d28e30247dbe3ae2ec85b1efe`. Here both inputs are choices. There is no way to pick a valid product for South in the same batch.

1. In a fresh directory, put [batched.xlsx](cases/depot42/batched.xlsx), [batched.json](cases/depot42/batched.json), [live.xlsx](cases/depot42/live.xlsx) and [live.json](cases/depot42/live.json) beside the released CLI on PATH. Run `dnacalc skin validate batched.json --workbook batched.xlsx`. The order starts with three units of Tea from North. B2 has a Stop list from `=INDIRECT($A$2)`. North stocks Tea and Milk, South stocks Rice and Beans.
2. Copy batched.xlsx to batched-order.xlsx. Run `dnacalc tui batched-order.xlsx --app` at 126×26. On Depot press Enter, Down, Enter to choose South. Press Tab, then Enter to see the products. Press Down and Enter for the second item, then Tab and Enter to Apply. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc get batched-order.xlsx A2 B2 D2 H2`, `dnacalc diff batched-order.xlsx` and `dnacalc print batched-order.xlsx --out batched.pdf`. Try the same order with `dnacalc set batched.xlsx A2 South B2 Milk --out check.xlsx --json`. Repeat with Beans.
4. Repeat on live.xlsx, using live in place of batched and omitting the final Tab and Enter for Apply. [depot.py](cases/depot42/depot.py) runs the two terminal sessions with Python 3 and pexpect.

| Mode | Products offered after choosing South | Saved and printed order | Workbook check |
|---|---|---|---|
| [Apply](cases/depot42/batched-order.xlsx) | Tea, Milk | South, Milk, 90 | Invalid |
| [Live](cases/depot42/live-order.xlsx) | Rice, Beans | South, Beans, 270 | OK |

**Observed** — Apply gives no Stop alert. H2 is the workbook author’s own warning. On reopening, B2’s Validation.Value is False. The CLI refuses South followed by Milk and accepts South followed by Beans. Entering Milk before changing the depot also leaves an invalid pair with the CLI. Both formulas match in diff in both App outputs.

**Expected** — The skinning guide in `docs/guide/skinning/index.html` describes committing all drafts together. Even if the list reflects the last saved depot while editing, Apply should catch the invalid combination. The terminal notes in section 2 of `docs/design/front-end/TERMINAL_APP.md` say validation lists are unavailable. The released terminal App does offer these text lists. For dependent lists, use live input, select the depot first and check the final pair before using the bill.

**Reproduction** — 2/2 independent folders with fresh workbooks. All four bindings per file passed. Checked all four PDFs and all 16 depot and product combinations across the two CLI runs. In a further 16 terminal sessions, typing or choosing the depot gave the same split with INDIRECT, IF, OFFSET and a pair of calculated cells as list sources.
