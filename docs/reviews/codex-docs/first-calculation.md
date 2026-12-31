# The first full calculation after opening can skip a seeded draw and run extra macro events

**High for reproducible calculations and event-driven workbooks.** Linux x86-64, libraries-v0.3.1 (`acc14436`), driver and guides at `588c3093`. The two interfaces disagree. I have not established which event count matches Excel.

1. In an empty folder install the published wheel as in `docs/guide/libraries/python.md`. Run [draw.py](cases/draw.py) with `python3 draw.py`. It creates a one-cell workbook with `=RAND()`, without macros or external data.
2. For each run open that file in a new engine with seed 7 and processor amd. Before reading anything, calculate the entire workbook once and read A1. Calculate and read once more. Compare `book.calculate(True)` with `book.application.call("CalculateFull")`. Only one workbook is open.
3. Repeat with one read of A1 before either calculation.

| First action on opening | First full calculation | Second full calculation |
|---|---:|---:|
| Calculate through workbook | 0.2761691758977556 | 0.9810210834661308 |
| Calculate through application | 0.9382335561859221 | 0.2761691758977556 |
| Read, then calculate through either | 0.2761691758977556 | 0.9810210834661308 |

**Observed** — The initial read returns 0.9382335561859221. With no such read, the workbook call already advances past this draw. The application call returns it. The offset persists on the next calculation.

**Check with no random numbers** — Put [events-s.xlsm](cases/events-s.xlsm) from the project's model generator beside [calc-events.py](cases/calc-events.py). Inspect the event handlers in `tools/xtask-harness/src/bench_models.rs` under `events` and run `python3 calc-events.py`. The script allows this fixture's macros in Guarded mode. The first change to Lines!A5 records the number of prior SheetCalculate events in Notes!A3. Without explicit calculation it records 2. After one full calculation it records **6 through the workbook and 4 through the application**. Each further calculation adds 2 to both. Each run records just one input edit.

**Expected** — The common guide's reproducibility advice and the two routes in `tools/model-drive/README.md` lead readers to expect equivalent full calculations on one file with fixed settings. The guide should explain any extra calculation on opening before readers compare results. An initial read made both seeded sequences agree here. No claim about Excel's choice of random numbers.

**Reproduction** — 2/2 independent fresh folders per script, new engine per measurement. In two additional comparisons with `model-drive`, using the released C library, one thread, processor 3, two repetitions and two rounds, events-s and watch-s both ended at 10 versus 8 in Notes!A3.
