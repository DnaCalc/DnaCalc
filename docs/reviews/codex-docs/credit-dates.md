# The recommended comparison misses a due date moving from 2026 to 2030

**High for reviewing payment deadlines.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Agent guide and `deploy/agent-skill/dnacalc/SKILL.md` at `727c33869171a7d238b0bc2cc313a6e38e618a57`.

1. Put the released CLI on PATH. In an empty folder start Bash with [old.xlsx](cases/credit-dates/old.xlsx) and [book.xlsx](cases/credit-dates/book.xlsx). To make the pair, install the released Python wheel from libraries-v0.3.1 and run [dates.py](cases/credit-dates/dates.py). It changes just the workbook's Date1904 setting between saves.
2. Follow “Workbooks in Git” linked from `docs/user/agents.md`. Run `diff <(dnacalc text old.xlsx) <(dnacalc text book.xlsx)` and then `echo $?`.
3. Run `dnacalc get old.xlsx C2 D2 --json`, `dnacalc diff old.xlsx` and `dnacalc print old.xlsx --out old.png --dpi 96`. Repeat with book.xlsx and book.png.
4. For an independent check run `dnacalc set old.xlsx E2 '=IF(C2<DATE(2027,1,1),B2,0)' --out old-check.xlsx --json`. Repeat with book.xlsx and book-check.xlsx. E2 counts the payment only if due before 2027.

| Print | Due in C2 | Credit ends in D2 | Amount due before 2027 |
|---|---|---|---:|
| [Original](cases/credit-dates/old-dates.png) | 24 Dec 2026 | 23 Jan 2027 | 1,200 |
| [Revised](cases/credit-dates/book-dates.png) | 25 Dec 2030 | 24 Jan 2031 | 0 |

**Observed** — The comparison prints nothing and exits 0. Even the JSON lines and the two get cell records are identical. Both files show 46380 and 46410, and the formula `=C2+30` passes diff in each. Only xl/workbook.xml changed, gaining `<workbookPr date1904="1"/>`. Both prints and both cutoff calculations reflect that setting correctly.

**Expected** — The instructions promise “everything a file holds” and recommend the listing to review changes. The two serial numbers need their date system to identify a deadline. The guide should say that this setting is missing from the listing and the cell reads. Check the printed dates or compare the workbook date systems before relying on a clean comparison. No date was transferred or retyped in this test.

**Reproduction** — 2/2 fresh folders with separate installations, independently generated pairs and identical print crops. No Git settings changed.
