# A script following the guide can report zero refused formulas when one cannot calculate

**Confusion — the file fails the check, but the stated reason can send the reader back to recalculate indefinitely.** CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Agent instructions at `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In an empty folder put the Linux CLI on PATH and copy [refused.xlsx](cases/refused.xlsx) to `book.xlsx`. It has the Python guide’s unsupported STOCKHISTORY in A1, with no cached answer, and a working `=1+2` in B1.
2. Follow the file check in `deploy/agent-skill/dnacalc/SKILL.md`. Run `dnacalc diff book.xlsx --json`. Read the refusal count and the two cell statuses.
3. Run `dnacalc get book.xlsx A1 B1 --json`, then `dnacalc recalc book.xlsx --out new.xlsx --json`.
4. Run `dnacalc diff new.xlsx --json`.

**Observed** — Both comparisons exit 1 and report `refused: 0`, `missing: 1`. A1’s only explanation is that the file holds no cached value. B1 matches. The read says compilation of A1 was refused. Recalculation also exits 1, counts one refusal and saves the file. The next comparison again hides the refusal behind the missing result.

**Expected** — The instructions say that `refused` counts formulas DNA Calc cannot calculate and direct the reader to report them. The guide should explain that a missing cache takes precedence in diff, so even a zero count can leave unsupported cells. Readers need recalc for that count and get for the reason. This is separate from the [exit status of get](get-success.md).

**Reproduction** — 2/2 independent folders with newly generated identical input files and fresh CLI processes. Neither comparison claimed a match for the whole workbook.
