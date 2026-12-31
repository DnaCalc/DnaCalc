# Paste Formulas replaces February’s orders with January’s and bills 425 instead of 740

**Data loss if saved.** The command description is misleading. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `8329dced3bab40bb999957d547e3484aab89471e`. Tested the terminal only.

1. In a fresh folder with the released CLI on PATH, run `dnacalc skin catalogue --json`. Find `classic.paste-formulas`. It says “Pastes only the formulas of the copied cells at the selection.” The same description is in `docs/guide/skinning/catalogue.json`.
2. Copy [months.xlsx](cases/months33/months.xlsx) to bill.xlsx. Run `dnacalc tui bill.xlsx --locale en-US` at 120×27. January has two formulas in B4 and B6. February has its own quantity, price and discount. Only its Goods and Due calculations are missing.
3. Press Right, Down and Shift+Down four times to select B2:B6. Press Ctrl+C and Right to C2. Press `/`, type `Paste Formulas` and press Enter. Press Escape to end copying, Ctrl+S to save and Ctrl+Q to quit.
4. Run `dnacalc text bill.xlsx`, `dnacalc diff bill.xlsx` and `dnacalc print bill.xlsx --out bill.pdf`. Check C2:C6.
5. In a fresh copy, transfer B4 to C4 and B6 to C6 separately with the same command. In another copy repeat step 3 but press Ctrl+Z after Escape and before saving.

| February | Units | Price | Goods | Discount | Due |
|---|---:|---:|---:|---:|---:|
| Before, or after Undo | 4 | 200 | blank | 60 | blank |
| [Paste Formulas on B2:B6](cases/months33/together.xlsx) | 3 | 150 | 450 | 25 | **425** |
| [Two individual pastes](cases/months33/each.xlsx) | 4 | 200 | 800 | 60 | **740** |

**Observed** — Both pastes produce the right formulas, `=C2*C3` and `=C4-C5`. The block paste also writes every typed number. No overwrite question appears. All four formulas pass diff and the PDF shows January’s 425 twice. Starting with [no January discount](cases/months33/no-discount.xlsx) even [clears February’s 60](cases/months33/blank.xlsx). Redo after Undo repeats the replacement.

**Expected** — A reader relying on “only the formulas” would expect to retain 4 × 200 less 60. The command description should explain that it also transfers constants and clears cells opposite blanks. Copy just the formula cells individually to preserve the rest. The overwrite review described in section 4 of `docs/user/classic-grid.md` did appear for Cut followed by ordinary Paste on this range. It did not appear after Copy. This is a documentation finding regardless of how Excel handles Paste Special.

**Reproduction** — 2/2 fresh directories for each route. Choosing Formulas through Ctrl+Alt+V, Down, Enter also gives 425, as does Paste Formulas and Number Formatting. [months.py](cases/months33/months.py) creates the examples and runs seven checks using Python 3, pexpect and libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Checked 14 PDFs and 52 saved formulas. Two further sets of four sessions verified the overwrite prompts.
