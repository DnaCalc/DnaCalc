# Undo while typing a rate reverses the saved loan amount and keeps the extra digit

**Data loss in the terminal App.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Skinning and terminal guides at `92633d1ef123ff393781b1058b2d2b894e7694bd`.

1. Put the released CLI on PATH. In a fresh folder copy [planner.xlsx](cases/last-field/planner.xlsx) to saved.xlsx. This is the skinning guide's loan planner with live inputs. Run `dnacalc tui saved.xlsx --app` at 110×24.
2. Press Tab to Loan. Type `300000`, then Tab to Rate. Press Ctrl+S and wait for Saved. In another shell in the same folder check `dnacalc get saved.xlsx B1 B2 B4`. The principal is 300,000 and the monthly payment is 1,610.46.
3. In Rate type `0.08`, then an extra `5`. With the rate still open press Ctrl+Z once, then Enter. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Run `dnacalc get saved.xlsx B1 B2 B4 --json`, `dnacalc diff saved.xlsx` and `dnacalc print saved.xlsx --out saved.pdf`.
5. On fresh copies omit the first save. Compare the same keystrokes with Backspace, Escape and undoing after Enter. To try all eight sequences place [undo.py](cases/undo32/undo.py) beside planner.xlsx and run `python3 undo.py` with pexpect installed.

| After typing 0.085 | Saved principal | Saved rate | Monthly payment to cents |
|---|---:|---:|---:|
| [Ctrl+Z, Enter after first save](cases/undo32/saved.xlsx) | **200,000** | **8.5%** | 1,537.83 |
| [Ctrl+Z, Enter without first save](cases/undo32/during.xlsx) | **200,000** | **8.5%** | 1,537.83 |
| [Backspace, Enter](cases/undo32/backspace.xlsx) | 300,000 | 8% | 2,201.29 |
| Ctrl+Z, Escape | 200,000 | 5% | 1,073.64 |
| Escape alone or [Enter, Ctrl+Z](cases/undo32/after.xlsx) | 300,000 | 5% | 1,610.46 |
| Enter alone or Ctrl+Z, Ctrl+Y, Enter | 300,000 | 8.5% | 2,306.74 |

**Observed** — Undo changes the principal back to 200,000 while the 5 remains in the draft rate. Enter accepts the entire 0.085. Even cancelling the rate after Undo leaves the smaller loan. All 35 formulas match the saved inputs.

**Expected** — “The one history” in `docs/guide/skinning/index.html` says “Ctrl+Z first undoes inside an open text draft.” Whatever part of the rate is undone, the confirmed principal should stay 300,000. Section 2 of `docs/design/front-end/TERMINAL_APP.md` should warn that Ctrl+Z can undo the previous workbook entry while a field is open. Use Backspace for the last digit or Escape to cancel the rate. Check the other inputs before saving.

**Reproduction** — 2/2 fresh folders, eight independent sessions in each. Checked the first save in both runs, the final values, the 16 PDFs and 560 formula comparisons. Verified the payments independently.

## A single Undo also replaces 16 years with 30

1. In a new folder copy [batch.xlsx](cases/undo32/batch.xlsx) to offer.xlsx and run `dnacalc tui offer.xlsx --app` at 120×30. This version waits for Apply. Press Tab, type `240000`, Tab, `0.08`, Tab, `16`, Enter. Press End, Shift+Tab and Enter to Apply, then Ctrl+S. Check B1:B3 on disk.
2. Press Home, Tab twice to Rate, type `0.09` then `5`. Press Ctrl+Z and Enter. Apply, save and quit as above. Compare with Backspace in place of Undo, or run [batch.py](cases/undo32/batch.py) with Python 3 and pexpect beside batch.xlsx.

In 2/2 fresh sets the first save held 240,000 at 8% over 16 years. [Undo during the rate edit](cases/undo32/batch-during.xlsx) left **200,000 at 9.5% over 30 years**, or 1,681.71 per month. [Backspace](cases/undo32/batch-correct.xlsx) gave the intended 240,000 at 9% over 16 years, or 2,362.84. Omitting Undo or immediately pressing Ctrl+Y after it gave 240,000 at 9.5% over 16 years. This is consistent with the terminal guide's description of Apply as one history entry. The risk is reaching that entry while typing in the next field. All eight PDFs agreed with the saved inputs and all 280 formula checks passed.
