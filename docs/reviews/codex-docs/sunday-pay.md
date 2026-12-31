# The recommended file comparison misses a cut from 1,500 to 750 for a Sunday shift

**High for reviewing pay estimates.** All four projections change and the comparison shows nothing. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Agent instructions linked from `docs/user/agents.md` at `32db7eddedbaaa82d24867f422fecafc1e3dbca7`.

1. Start Bash in an empty folder with the released CLI on PATH and [old.xlsx](cases/week78/old.xlsx) and [book.xlsx](cases/week78/book.xlsx) beside each other. To generate both, install the release wheel as in python.md and run [hours.py](cases/week78/hours.py) with Python 3. Each sheet pays 75 per weekday hour and 150 per Sunday hour. The initial eight weekday and two Sunday hours cost 900.
2. Follow “Workbook files” and “Workbooks in Git” in `deploy/agent-skill/dnacalc/SKILL.md`. Run `dnacalc text book.xlsx`, then `diff <(dnacalc text old.xlsx) <(dnacalc text book.xlsx)` and `echo $?`.
3. Run `dnacalc get old.xlsx E3 E4 E5 E6` and `dnacalc get book.xlsx E3 E4 E5 E6`. Compare both sets of values with `dnacalc print old.xlsx --out old.pdf` and `dnacalc print book.xlsx --out book.pdf`. Run `dnacalc diff` on each workbook.
4. Check the six-hour offer by entering it directly. Run `dnacalc set book.xlsx B3 6 --out book-six.xlsx` and `dnacalc get book-six.xlsx B4 E5`. Repeat with old.xlsx and old-six.xlsx.

| Original | Revised |
|---|---|
| ![Pay ranges from 900 to 1,800](cases/week78/old.png) | ![Pay ranges from 450 to 900](cases/week78/book.png) |

**Observed** — The comparison prints nothing and exits 0. Both JSON listings have the same lines. They show the four choices in D3:D6 and omit every payment beside them, including the first. The saved and recalculated amounts agree in each file and all six formulas pass diff. Entering six Sunday hours gives 1,500 in both B4 cells.

**What changed** — The revised Data Table varies weekday hours B2 instead of Sunday hours B3. At six hours the original projects eight weekday hours plus six on Sunday. The revision pays six weekday hours and two Sunday hours. The heading still says Sunday hours. The script prints the two different Formula2 readings for E3, `=TABLE(,B3)` and `=TABLE(,B2)`.

**Expected** — The instructions describe the listing as showing “everything a file holds, one line a cell”. A reviewer needs to see the four changes in pay even if the listing cannot describe the table. The guide should tell readers to compare the saved results using get on the whole output range and check the chosen input. The table arithmetic itself agrees with the selected inputs.

**Reproduction** — 2/2 fresh directories with independently generated pairs. Checked eight PDFs, stored inputs, cached and recalculated amounts and 48 matching formula results including the six-hour controls.
