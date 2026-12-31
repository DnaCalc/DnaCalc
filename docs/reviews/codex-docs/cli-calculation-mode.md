# A command-line edit silently switches a manual workbook to automatic calculation

**High — a saved workbook setting changes.** Linux x64 CLI `linux-v0.3.0` at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guide commit `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. Put the released CLI on PATH. Copy [manual.xlsx](cases/manual.xlsx) and [autoNoTable.xlsx](cases/autoNoTable.xlsx) to a fresh folder.
2. Run `unzip -p manual.xlsx xl/workbook.xml` and find `calcMode="manual"` in calcPr.
3. Follow §2 of `docs/guide/LINUX.md`. Run `dnacalc set manual.xlsx B3 0.115 --out edited.xlsx --json`, then independently `dnacalc recalc manual.xlsx --out recalculated.xlsx --json`.
4. Inspect xl/workbook.xml in each output as in step 2. Repeat with autoNoTable.xlsx as the input.

**Observed** — All four outputs specify `calcMode="auto"`. Both commands report successful saves and give no notice that the calculation mode changed. Even recalculating without editing a cell loses the original preference.

**Expected** — The guide describes a one-time calculation and save. A user may intentionally keep a large workbook in Manual or Automatic Except Data Tables to control when costly calculations run. Saving should preserve that choice unless a change is requested. If the release always saves as automatic, tell readers about the change before they replace the original.

**Reproduction** — 2/2 fresh directories for each input mode and each command. This concerns the setting in the resulting file. No Excel session was used.

**Additional check** — With the CLI built from `588c3093`, the manual.xlsx recalc command still changed calcMode to auto in 2/2 fresh folders.
