# Typing Milk orders Ice for 500 even if the next key is Escape

**High for order entry.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `073564bf387cde6b0e2d772daeb3bdb480598a6e`.

1. Put the released CLI on PATH. In a fresh folder put [live.xlsx](cases/ice49/live.xlsx), [live.json](cases/ice49/live.json), [batched.xlsx](cases/ice49/batched.xlsx) and [batched.json](cases/ice49/batched.json). The form orders 100 cases. B1 has a Stop list of Bread, Milk and Ice. B3 looks up the unit price with XLOOKUP.
2. Run `dnacalc skin validate live.json --workbook live.xlsx`. Run `dnacalc set live.xlsx B1 Milk --out cli.xlsx`, then `dnacalc get cli.xlsx B1 B3 B4`. Run `dnacalc set live.xlsx B1 Tea --out invalid.xlsx` to check that the rule rejects an unlisted product.
3. Copy live.xlsx to review.xlsx. Run `dnacalc tui review.xlsx --app` in a 126×26 terminal. At Item type the four letters `Milk` one at a time. Watch the form after the second letter. Press Escape, Ctrl+S, wait for Saved and press Ctrl+Q.
4. Run `dnacalc get review.xlsx B1 B3 B4`, `dnacalc diff review.xlsx` and `dnacalc print review.xlsx --out review.pdf`. Repeat on fresh copies with Enter instead of Escape and with the choices below. For batched.xlsx press End, Shift+Tab and Enter to Apply before saving.

| Keys at Item, starting at Bread | Saved item | Printed bill in both modes |
|---|---|---:|
| Type Milk, [Escape](cases/ice49/live-escape.xlsx) or [Enter](cases/ice49/batched-enter.xlsx) | Ice | **500.00** |
| [Enter, Down, Enter](cases/ice49/live-choose.xlsx) or Enter then M | Milk | 2,199.00 |
| Paste the word Milk, Enter | Bread | 1,850.00 |
| Type Milk, Enter, then Ctrl+Z after committing | Bread | 1,850.00 |
| In the grid, Right to B1, type Milk, Enter | Milk | 2,199.00 |

**Observed** — `M` opens Choose with Bread highlighted. The `i` immediately selects Ice. The `l` opens Choose again, now on Ice. The `k` has no effect. Escape cancels only that second menu. In live mode the bill has already changed. In batched mode Ice is ready to apply. All three bindings pass, Tea is refused and both formulas match in every saved order.

**Expected** — Section 2 of `docs/design/front-end/TERMINAL_APP.md`, linked from MAKE_A_VIEW, says typing goes into the focused input and Enter, Tab or an arrow enters it. It also says a validation list is unavailable. The released App offers the list and treats a matching letter inside it as an immediate choice. A reader following the typing instructions needs to know that even a complete, correctly capitalized product can pick another one before confirmation. Open the list with Enter first and use arrows and Enter, or type in the grid. Check Item before Apply. Use Undo to reverse a committed choice.

**Reproduction** — 2/2 fresh directories. [order.py](cases/ice49/order.py) creates the forms with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. [choose.py](cases/ice49/choose.py) uses Python 3 and pexpect. Verified 28 separate terminal sessions, 28 PDF pages and 56 formula matches. Desktop and browser unchecked.
