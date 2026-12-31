# North’s filtered sales report prints South’s rebate on a second page

**High for sharing branch reports.** The sales and subtotal on page one are correct. The attachment includes a private term for a different depot. This is a missing warning in the Linux instructions. [Excel behaviour](excel-questions.md) is unverified. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `e7eda5eba4ecb56d28e30247dbe3ae2ec85b1efe`. All data is invented.

1. In a fresh folder put the released CLI on PATH with [north.xlsx](cases/notes42/north.xlsx) and [public.xlsx](cases/notes42/public.xlsx). The filter shows North’s two sales. South’s 200 in B3 has a closed note, “South rebate 45”. Both workbooks contain that note. Only north.xlsx prints notes at the end of the sheet.
2. As in the agent guide, run `dnacalc text north.xlsx` and `dnacalc print north.xlsx --out north.pdf`. Check the listing for the rebate. Read both pages of the PDF.
3. Run `dnacalc print north.xlsx --out north.png --dpi 110` and inspect north-1.png and north-2.png. Compare with `dnacalc print public.xlsx --out public.pdf`.
4. Repeat with [hidden.xlsx](cases/notes42/hidden.xlsx) where row 3 is manually hidden and [both.xlsx](cases/notes42/both.xlsx) where both depots are visible.

| North, page one | North, page two |
|---|---|
| ![North sales of 150 and 65 total 215](cases/notes42/north-1.png) | ![The closed note on the filtered row prints South rebate 45](cases/notes42/north-2.png) |

**Observed** — The text listing includes the hidden sale but omits the rebate. The PDF and PNG both put South’s B3 note on a separate page even though the row is absent and SUBTOTAL excludes its 200. Hiding row 3 manually gives the same two pages. With both depots visible the first page totals 415. Turning off note printing gives the same North page and no second page.

**Expected** — Readers following “Workbook files” in `deploy/agent-skill/dnacalc/SKILL.md` are told that text shows everything a file holds. That check misses a term that will appear on paper. Section 2 of `docs/guide/LINUX.md` should warn that filtering or hiding rows can leave their notes in the printed report. Check the sheet’s note setting and every output page before sharing. Turning off note printing leaves the original note in the workbook.

**Reproduction** — 2/2 independent folders. [notes.py](cases/notes42/notes.py) generates all four workbooks with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Recalculation before printing, opening the note and a print area including B3 gave the same result. Two separate print areas excluding row 3 omitted the note.

**Keeping just North on paper** — On a fresh copy of north.xlsx run `dnacalc tui north.xlsx` in a 128×24 terminal. Press Ctrl+G, type `A1:B5`, press Enter and then Alt+; for Visible Cells Only. Press `/`, type `Set Print Area`, press Enter, Escape, Ctrl+S, wait for Saved and quit with Ctrl+Q. Print again. The two visible areas A1:B2 and A4:B5 each get a page. The second page shows North’s 65 and the 215 subtotal. Neither page mentions South. This worked on two fresh copies each of north.xlsx and hidden.xlsx. The workbook still holds the rebate.
