# The pivot examples tell readers to expect failures for formulas the CLI calculates

**Confusion for anyone assessing pivot support.** Linux CLI v0.3.0 (`f1f21a8a`), sample README and files at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. In a fresh folder put the released `dnacalc` on PATH and set `fixtures` to the clone's `crates/calc-host/tests/fixtures` directory. Read the last paragraph of `pivot/README.md` there.
2. Run `dnacalc diff "$fixtures/pivot_getpivotdata/oracle.xlsx" --json` and `dnacalc diff "$fixtures/pivot_cube/oracle.xlsx" --json`.
3. Copy [pivot-check.py](cases/pivot-check.py) here. Run `python3 pivot-check.py "$fixtures/../../../.."`. This makes two local copies, each with a single cached formula result changed to 1. It leaves the formulas, pivot tables and embedded model intact.
4. Run `dnacalc get pivot_getpivotdata.xlsx GPD!B2 --json` and `dnacalc get pivot_cube.xlsx Sheet1!A68 --json`. Run `dnacalc diff` on each copy.

**Observed** — On the originals all 123 GETPIVOTDATA and 131 CUBE results match. Both edited copies show 1 cached and provenance `calculated`. The results are 7162.75 for B2 and 42.3 for A68. Each diff finds the one changed value and exits 1.

**Expected** — The README describes the two sets as “not calculated yet: file-cached” and says they count as failures. Readers need to know that these examples now calculate from the pivot output and the in-file model. Refreshing source data is separate. In the CUBE example, changing V2 from 10 to 100 kept the total at 42.3 until RefreshAll gave 132.3, as the individual example describes. No claim here about server connections or the current corpus scoring command.

**Reproduction** — 2/2 fresh directories with new copies of both examples, separate CLI processes and both changed-cache controls.
