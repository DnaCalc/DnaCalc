# Retyping the displayed 200 in the terminal cuts a total from 600 to 200

**High — a routine update can remove two amounts from a report.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. Put the released CLI on PATH. In a fresh folder copy [book.xlsx](cases/sorted/book.xlsx) there and duplicate it as terminal.xlsx. Run `dnacalc get book.xlsx A1 A2 A3 B1 --json`. A1 sorts C1:C3, displaying 100, 200 and 300 down column A. B1 uses `AGGREGATE(9,6,A1:A3)` to add the numbers while ignoring errors.
2. Start `dnacalc tui terminal.xlsx`. Press Down to select A2, type the 200 already there and press Enter. Save with Ctrl+S and leave with Ctrl+Q.
3. Repeat from the untouched original using `dnacalc set book.xlsx A2 200 --out new.xlsx --json`. Run `dnacalc get new.xlsx A1 A2 A3 B1 --json` and `dnacalc diff new.xlsx`. Check terminal.xlsx with the same two commands.
4. As controls run `dnacalc set book.xlsx C2 200 --out control.xlsx` and `dnacalc set new.xlsx A2 '' --out clear.xlsx`. Read the same four cells in each.

**Observed** — Both routes accept the entry. A2 becomes a literal 200 blocking the sorted list. A1 shows #SPILL!, A3 goes blank and B1 falls to **200**. The CLI write shows only the requested 200, reports zero refusals and exits 0. Both formulas in the [result](cases/sorted/new.xlsx) match on diff. Entering 200 in the source cell or clearing the new obstruction restores the total of 600.

**Expected** — Section 15 of `docs/user/classic-grid.md` describes the extra results of a spilling formula as read-only and says typing directs the user to the formula. The Omarchy terminal and Linux command guides need to explain that this safeguard does not apply to their entry commands. Readers should check whether the intended target is a calculated result and edit the source instead. The resulting calculation makes sense once A2 has become an input. The problem is how easy it is to turn it into one, even by retyping its current value.

**Reproduction** — 2/2 freshly generated automatic workbooks, each with separate CLI and terminal copies and both controls. No manual calculation or delayed update involved.

## A live App protects SORT itself but accepts an edit to the next result

Guides at `9a3bc227c8e9d69f7c3c988f301192ff02447fb4`, same Linux release. The skinning guide describes an input as disabled when its cell holds a formula. A cell filled by a formula elsewhere can still be editable, even when it became a result while the form was open.

1. In a fresh folder copy [extra.xlsx](cases/list30/extra.xlsx) and [extra.json](cases/list30/extra.json). Run `dnacalc skin validate extra.json --workbook extra.xlsx`. All four bindings pass. Copy extra.xlsx to confirm.xlsx. Run `dnacalc tui confirm.xlsx --app` at 110×24. The two orders total 350 and Amount points to empty B5.
2. Type `6` in Orders and press Enter. The sorted list grows to six amounts totalling 645. B5 is now its fourth result and Amount displays 120.
3. Press Tab to Amount. Type the displayed `120` and press Enter. Press Ctrl+S, wait for Saved and press Ctrl+Q. Run `dnacalc get confirm.xlsx A5 B2 B5 C2 D2`, `dnacalc diff confirm.xlsx` and `dnacalc print confirm.xlsx --out confirm.pdf`.
4. Repeat with [start.xlsx](cases/list30/start.xlsx) and [its page](cases/list30/start.json) where Amount points to B2. Retype 35. In [source.xlsx](cases/list30/source.xlsx) with [this page](cases/list30/source.json) change Amount to 125. That edits A5 in the original sales.

**Observed** — In [the first result](cases/list30/confirm.xlsx) B5 becomes a literal, B2 shows #SPILL! and the printed bill falls to **0** through IFERROR. Both formulas match. Ctrl+Z before saving restored 645. B2 itself refused entry and kept 645. Editing A5 gave 650. Authors should keep editable fields outside the largest area a list can occupy and bind corrections to the original sales.

**Reproduction** — 2/2 fresh folders with [planner.py](cases/list30/planner.py) using the published Python 0.3.1 wheel, then [grow.py](cases/list30/grow.py) with pexpect. The 12 terminal sessions included controls stopping after six orders and entering 125 in B5. Corresponding saved workbooks and all printed figures agreed across runs.
