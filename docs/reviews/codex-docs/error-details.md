# Changing an unrelated cell removes the reasons saved with four formula errors

**Loss of diagnostic data.** Linux CLI v0.3.0 (`f1f21a8a`), README and workbook sample at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. Put the Linux CLI on PATH. Copy [reasons.py](cases/reasons.py) into an empty folder. Run `python3 reasons.py /path/to/DnaCalc`, supplying the checkout directory.
2. The script packages the unmodified parts in `crates/calc-doc/tests/fixtures/d1/oxdoc/w010-rich-error-cell-edit`, as described in its README. It runs `dnacalc recalc book.xlsx --out control.xlsx` and `dnacalc set book.xlsx H10 12 --out new.xlsx`.
3. Compare the three groups printed by the script. It follows each cell's value metadata reference to the error information in the file. Run `dnacalc diff new.xlsx --json`.

| Cell | Original and recalculated copy | After entering 12 in H10 |
|---|---|---|
| B1 | #FIELD!, field Price, subtype 0 | #FIELD! only |
| C1 | #CALC!, subtype 1 | #CALC! only |
| D1 | #VALUE!, subtype 10 | #VALUE! with no detailed record linked |
| E1 | #CALC!, subtype 24 | #CALC! only |

**Observed** — The formulas and their inputs are unchanged. C1 and E1 now point to the same generic error. The original details remain in the archive but the cells no longer point to them. Saving succeeds and all four formulas pass diff.

**Expected** — The root README describes round-trip fidelity. The example's README identifies the distinct reasons in the file. A reader should be able to edit an unrelated quantity without losing those distinctions, or be warned that only the broad error survives. This concerns calculated errors. No formula was refused and no save failed. How Excel would display the changed file was not checked.

**Reproduction** — 2/2 newly assembled workbooks in separate directories. Both recalculation controls kept the four details.
