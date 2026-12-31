# Saving an untouched invoice in the terminal puts a cancelled charge back on the bill

**High for collections.** A script reading the stored amount can collect 225 when only 75 is due. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `f892b84e054faeac5a4a4eb4696c398e02beb184`.

1. Put the released CLI on PATH in a fresh folder. Copy [marked.xlsx](cases/mark50/marked.xlsx) to bill.xlsx. Delivery costs 75. Assembly at 150 is crossed out in B3. Following “The information functions” in `docs/architecture/LINUX_ADDINS.md`, the sheet name Cancelled uses `=GET.CELL(23,$B$3)` to read the strikethrough. C3 charges zero when Cancelled is true and uses the list price if the check fails. No VBA project or add-in is needed.
2. Run `dnacalc diff bill.xlsx` and `dnacalc get bill.xlsx C3 C4`. All three formulas match. Assembly costs zero and Due is 75.
3. Follow `docs/user/README.md` and run `dnacalc tui bill.xlsx` in a 126×26 terminal. Check Due. Without editing anything press Ctrl+S, wait for Saved, then quit with Ctrl+Q.
4. Run `dnacalc text bill.xlsx`, `dnacalc get bill.xlsx C3 C4 --json`, `dnacalc diff bill.xlsx` and `dnacalc print bill.xlsx --out bill.pdf`. Compare the stored amount with the PDF.
5. Repeat on a fresh copy. Before saving press Right and Down to B2, type 90, press Enter and then F9. Compare with `dnacalc set marked.xlsx B2 90 --out set.xlsx` on the original.

| Route | Stored assembly | Stored due | Printed due |
|---|---:|---:|---:|
| Original | 0 | 75 | 75 |
| [Terminal save without editing](cases/mark50/unchanged.xlsx) | 150 | **225** | 75 |
| [Delivery changed in terminal, F9](cases/mark50/marked-term.xlsx) | 150 | **240** | 90 |
| Delivery changed with set | 0 | 90 | 90 |

**Observed** — The terminal already shows 225 on opening. The saved file still has the strikethrough, name and both formulas. Diff catches the two changed results and exits 1. Omitting F9 gives the same overcharge. [Without IFERROR](cases/mark50/direct.xlsx) the terminal shows and saves #NAME? for both charges in C3:C4. With [assembly still requested](cases/mark50/visible.xlsx) the edited bill correctly totals 240 everywhere.

**Expected** — Opening and saving should preserve the cancellation. The Omarchy README warns that the terminal runs no macros. It should also warn that an ordinary .xlsx can rely on an information function inside a defined name that works in get, set and print with macros off. A fallback can hide its failure. For this invoice a [TRUE flag in B6](cases/mark50/flag.xlsx) under the same name kept the edited bill at 90 in every route. Check diff after saving before using stored totals.

**Reproduction** — 2/2 fresh folders with new inputs. [service.py](cases/mark50/service.py) creates the four books with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Run [delivery.py](cases/mark50/delivery.py) with Python 3 and pexpect, then [check.mjs](cases/mark50/check.mjs) with the same release in Node. Node kept the cancellation after changing delivery. Checked 12 terminal sessions, 22 PDFs and 30 saved workbooks.
