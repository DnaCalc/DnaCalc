# Replaying a recorded clock moves a payment check back four years

**High for reproducing a statement.** The library guides leave out which calendar the clock input uses. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `8c25b1dd741f06bb030307e07819aa06b5cf5530`.

1. In a fresh folder install the released wheel or npm archive as in `docs/guide/libraries/python.md` or `javascript.md`. Run [cutoff.py](cases/replay28/cutoff.py) with `python3 cutoff.py` or [cutoff.mjs](cases/replay28/cutoff.mjs) with `node cutoff.mjs`.
2. The scripts get a fixed start from a standard engine using DATE and TIME for 24 December 2026 at 09:30. Start a new engine with that number as `now`, seed 7, processor amd and the 1904 calendar. Record the number returned by NOW. Check its date with TEXT.
3. Calculate `=IF(NOW()>=DATE(2026,12,24)+TIME(9,0,0),1200,0)` as a standalone formula and in a fresh workbook with Date1904 turned on before writing any cells. Save the payment in B2 and the standalone answer in C2.
4. Repeat with the **recorded NOW number** as the fixed clock on an otherwise identical new engine. Repeat again with the original start number. Try all three with the standard calendar.
5. With the CLI from linux-v0.3.0 at `f1f21a8a`, run `dnacalc text py-1904.xlsx` and `dnacalc text py-1904-replay.xlsx`. For Node use the js prefix. Read the saved answers before any recalculation with the current clock.

| Run | Clock input | NOW result | Date at 09:30 | Due in B2 and C2 |
|---|---:|---:|---|---:|
| Standard, including replay | 46380.395833 | 46380.395833 | 24 Dec 2026 | 1,200 |
| [1904, original](cases/replay28/py-1904.xlsx) | 46380.395833 | 44918.395833 | 24 Dec 2026 | 1,200 |
| [1904, replay](cases/replay28/py-1904-replay.xlsx) | 44918.395833 | 43456.395833 | **23 Dec 2022** | **0** |
| 1904, repeat original input | 46380.395833 | 44918.395833 | 24 Dec 2026 | 1,200 |

**Observed** — The replay loses 1,462 days. The table rounds for display only. The scripts pass the full result directly. No native date objects, time zone conversions, workbook imports or edits to an existing calendar are involved.

**Expected** — “The same answers every time” in the shared library guide recommends fixing the clock. The released `dnacalc_functions.h` describes `now` as an Excel serial and says dates count from 1904 when that setting is on. A reader could reasonably record NOW to replay a calculation. Explain that the fixed clock input still takes the standard calendar's serial even when NOW returns a 1904 serial. Keep the original clock input for replay. This may be an intentional convention.

**Reproduction** — 2/2 fresh folders with separate installations and processes per language. Verified the saved dates and amounts in all 24 files with the CLI and checked each workbook's calendar setting.
