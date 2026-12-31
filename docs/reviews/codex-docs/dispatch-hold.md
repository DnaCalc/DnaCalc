# The printed dispatch list loses an open instruction to hold 20 units

**High for staff working from the printout.** Blue’s 20 units appear ready to ship. The instruction to wait for a deposit survives in the workbook. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `e7eda5eba4ecb56d28e30247dbe3ae2ec85b1efe`.

1. Put the released CLI on PATH in a fresh folder with [dispatch.xlsx](cases/notes42/dispatch.xlsx), [none.xlsx](cases/notes42/none.xlsx) and [end.xlsx](cases/notes42/end.xlsx). Each has the note “HOLD for deposit” open on B3. Its box fits inside the A1:E10 print area. Only the setting for printing notes differs.
2. Follow section 2 of `docs/guide/LINUX.md` with `dnacalc print dispatch.xlsx --out dispatch.pdf`. Read the Blue row and check for the note. Repeat with `dnacalc print dispatch.xlsx --out dispatch.png --dpi 110`.
3. Run `dnacalc print none.xlsx --out none.png --dpi 110` and `cmp dispatch.png none.png`. Then run `dnacalc print end.xlsx --out end.pdf` and check the last page.
4. Run `dnacalc recalc dispatch.xlsx --out copy.xlsx`, then `dnacalc print copy.xlsx --out copy.pdf`. Check again.

| As displayed on sheet | At end of sheet, second page |
|---|---|
| ![All 45 units listed with no hold beside Blue](cases/notes42/dispatch.png) | ![The missing instruction for B3 on the notes page](cases/notes42/end-2.png) |

**Observed** — All print commands succeeded. The two PNG files were byte-identical. The PDF page drawing instructions also matched those with note printing off. Both dispatch PDFs omit the hold. Reopening confirms that B3’s Comment.Visible is True, PrintComments is 16 and the sheet XML says `cellComments="asDisplayed"`. Changing just this setting to `atEnd` prints the instruction.

**Expected** — “Notes that stay open” in `docs/user/classic-grid.md` says open notes print where they stand with As displayed on sheet. The browser work recorded in dc-971p.57 covers this feature. The Linux instructions should say the released CLI can omit the note without warning. Put dispatch conditions in visible cells or use At end of sheet and check the extra page. This test covers offline printing only.

**Reproduction** — 2/2 fresh folders, including newly generated files and recalculated copies. Removing the explicit print area gave the same result. [notes.py](cases/notes42/notes.py) creates the files with the Python wheel from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.
