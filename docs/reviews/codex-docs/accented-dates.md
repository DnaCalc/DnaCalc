# Three French dates turn into unexplained numbers on a printed schedule

**Confusion — correct dates stored, misleading display.** Linux x64, Python libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, CLI v0.3.0 at `f1f21a8a`, guides at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. Start in an empty folder with the released wheel installed as in `docs/guide/libraries/python.md`. Run [accents.py](cases/months/accents.py) with `python3 accents.py`. It selects `fr-FR` and fixes the year at 2026.
2. Enter `24/1` through `24/12` in column A. Read each cell's Range.Text and enter that exact string into the next column. Both columns start in General format and are 22 characters wide.
3. Save, reopen and compare the two Text readings, the format in B and the equality test in C. Print the [result](cases/months/dates.xlsx) with `dnacalc print dates.xlsx --locale fr-FR --out dates.png --dpi 100`.

| Row | Date shown in A | Same date in B | Format in B |
|---|---|---|---|
| 3 | 24-févr | 46077 | General |
| 9 | 24-août | 46258 | General |
| 13 | 24-déc | 46380 | General |

**Observed** — The printed schedule shows serial numbers on the three lines with accented month names. All twelve equality checks give TRUE. The other nine labels, including `24-janv` and `24-nov`, get the date format `d-mmm` and remain readable.

**Expected** — The shared library guide illustrates date entry with a day and abbreviated month. Having recognized all twelve dates, entry should keep all twelve readable. The guide should warn readers who rely on automatic formatting that accented names can leave the cell in General. The numeric day/month inputs in column A worked throughout. This is distinct from [the German March case](missing-march.md), where a date stays text.

**Reproduction** — 2/2 independent script runs with fresh workbooks, separate engines on reopen and the same three differences each time. Both CLI prints succeeded and the first was inspected visually.
