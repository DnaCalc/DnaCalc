# Comparing two saved bills shows no change when the amount rises from 100 to 125

**High for workbook review.** Linux CLI v0.3.0 (`f1f21a8a`), Python libraries-v0.3.1 (`acc14436`), agent guide at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. Put the unpacked Linux CLI on PATH. In a fresh folder with [old.xlsx](cases/due/old.xlsx) and [book.xlsx](cases/due/book.xlsx), open Bash. To make the pair from scratch, install the release wheel as in the Python guide and run [due.py](cases/due/due.py). It saves the same formula on either side of a payment deadline using the library's fixed clock.
2. Follow “Workbook files” and “Workbooks in Git” in `deploy/agent-skill/dnacalc/SKILL.md`. Run `dnacalc text book.xlsx`, then `diff <(dnacalc text old.xlsx) <(dnacalc text book.xlsx)` and `echo $?`.
3. Run `dnacalc get old.xlsx B1 --json` and `dnacalc get book.xlsx B1 --json`. Compare the **cached** values. The live calculation depends on today's date.

**Observed** — The listing shows the sheet and A1, whose HSTACK formula returns the label “Due” and an amount in B1. Both listings stop at the label. Even with `--json` there is no B1 line. The comparison prints nothing and exits 0. The two cached B1 values are 100 and 125, also present in the worksheet XML. No one edited either file after saving.

**Expected** — The guide promises “everything a file holds, one line a cell”. A reviewer needs to see B1 change or be told that this listing omits results outside the first cell of a spilling formula. To review the amount, compare the saved value with `get` on B1 in both files. This checks two saved files, a different operation from [checking one file against recalculation](spill-diff.md).

**Reproduction** — 2/2 freshly generated pairs in separate directories, with fresh Python and CLI processes.
