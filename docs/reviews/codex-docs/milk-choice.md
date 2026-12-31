# The order App highlights Bread when the current order is for milk

**Confusion with a billing consequence.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `40ddd1ca17fc219d951dcbf101d683804d859e50`. The highlight is visible. The order changes only if the user confirms it.

1. Put the released CLI on PATH. In a fresh folder put [shop.xlsx](cases/order44/shop.xlsx) and [order.json](cases/order44/order.json). The App uses the library guides’ bread and milk prices. A2 has a Stop list from F2:F3 containing Bread and Milk. The order is for 100 cases.
2. Following §2 of `docs/guide/LINUX.md`, run `dnacalc set shop.xlsx A2 milk --out lower.xlsx`, then `dnacalc get lower.xlsx A2 C2 D2`. Try `dnacalc set shop.xlsx A2 Tea --out check.xlsx` to verify the Stop rule. Run `dnacalc skin validate order.json --workbook lower.xlsx`.
3. Copy lower.xlsx to review.xlsx. Run `dnacalc tui review.xlsx --app` at 126×26. Read Item and Bill. Press Enter to open the list and check which item is highlighted. With no typing or arrow keys, press Enter again to confirm. Press Ctrl+S, wait for Saved and press Ctrl+Q.
4. Run `dnacalc text review.xlsx`, `dnacalc diff review.xlsx` and `dnacalc print review.xlsx --out review.pdf`. Repeat from step 2 using `Milk` and `MILK`. On fresh copies also press Escape in the list or Down before confirming.

| Accepted entry | Bill on opening | Highlight | Order after confirming |
|---|---:|---|---|
| milk | 2,199.00 | Bread | [Bread, 1,850.00](cases/order44/lower-confirm.xlsx) |
| Milk | 2,199.00 | Milk | Milk, 2,199.00 |
| MILK | 2,199.00 | Bread | Bread, 1,850.00 |

**Observed** — Validation and XLOOKUP accept all three spellings. Tea is refused. Both App bindings pass. The list starts on the first product for two spellings. Escape keeps the exact entry in all three cases. Down then Enter selects Milk for the two affected spellings. Both formulas match after every save and the PDFs agree.

**Expected** — The Apps section of `docs/user/README.md` presents the page as a way to use the model without opening the sheet. A valid current product with a unique match should be highlighted when its list opens. The terminal compares the entry with the list text exactly and falls back to the first item (`edit_input` in `apps/dna-terminal/src/app.rs`). The skinning guide should warn authors that the initial choice can differ from the valid cell value. Use the list’s capitalization when preparing orders and Escape to review without changing the selection.

**Reproduction** — 2/2 fresh folders with [order.py](cases/order44/order.py) using libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, followed by [review.py](cases/order44/review.py) with Python 3 and pexpect. Verified 18 sessions, 18 PDFs and all 36 formula comparisons. Desktop and browser unchecked.
