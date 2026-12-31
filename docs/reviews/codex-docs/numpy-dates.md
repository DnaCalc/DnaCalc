# Two dates one day apart become 86,400,000,000,000 days apart in a Python import

**High — wrong data saved without warning.** Linux x86-64, Python 3.14.4, NumPy 2.3.5, DNA Calc wheel libraries-v0.3.1 (`acc14436`). Guide at `588c3093`.

1. Start in a fresh folder with NumPy already available. Install the published wheel as in `docs/guide/libraries/python.md`. Run [numpy-dates.py](cases/numpy-dates.py) with `python3 numpy-dates.py`.
2. The script supplies 24 and 25 December 2026 in three ways. A uses a list of Python dates, B a NumPy array of dates in days, and C the same dates at nanosecond precision. Compare the results of passing each to MIN.
3. Write each pair into the first two cells of its column. Subtract the first date from the second in row 3 and take YEAR of the first in row 4.
4. Save dates.xlsx and open it with a fresh engine. Compare the three columns again.

| Input | MIN and first cell | Difference | YEAR |
|---|---:|---:|---:|
| Python dates | 46380 | 1 | 2026 |
| NumPy datetime64[D] | 46380 | 1 | 2026 |
| NumPy datetime64[ns] | 1.7980704e+18 | 86400000000000 | #NUM! |

**Observed** — No exception at import. Both the direct function and the workbook receive nanosecond counts as ordinary numbers. Reopening preserves the wrong values. The wheel's `dnacalc/_library.py` calls `tolist()`, which here returns dates for the day array and integers for the nanosecond array.

**Expected** — The Python guide says a NumPy array can stand in for a list, and the shared guide measures dates in days. Changing precision for two midnights should preserve the day count or produce an explicit refusal. For whole dates, readers need to know to use Python dates or day-resolution arrays. Converting to days would discard a time of day.

**Reproduction** — 2/2 new folders, Python processes and workbooks. No pandas dependency or Excel comparison.

## The same import doubles the charge for three short bookings

Linux x64, the same Python and NumPy versions, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `e7eda5eba4ecb56d28e30247dbe3ae2ec85b1efe`.

1. In a fresh folder with NumPy installed, install the released wheel as in the Python guide. Run [hours.py](cases/hours43/hours.py) with Python 3. It subtracts the start of each booking from its end. NumPy confirms durations of two, four and six hours.
2. Import the resulting `timedelta64[ns]` column directly in B. In D import the same column divided by `np.timedelta64(1, "D")` to express each duration in days. Multiply each entry by 24 for hours, cap each booking at eight hours with MIN and charge 75 per hour.
3. Reopen and calculate in full. Run `dnacalc diff hours.xlsx` and `dnacalc print hours.xlsx --out hours.pdf` on [the result](cases/hours43/hours.xlsx).

**Observed** — All three bookings reach the daily maximum of 600 in C. The printed total is **1,800**. E shows 150, 300 and 450 for **900**. Direct SUM and the worksheet both give 43,200,000,000,000 for the imported durations and 0.5 after the division. All ten formulas match. Trying SUM with durations in hours, minutes, seconds, milliseconds or microseconds instead raises a TypeError about datetime.timedelta.

**Expected** — Twelve hours at 75 cost 900. The cap conceals the size of the input error. The Python guide should tell readers to convert elapsed times to fractional days before passing them to the library. Simply changing the array precision does not give the right units here.

**Reproduction** — 2/2 fresh installs, independently generated files, full recalculations and PDF prints. The workbooks were byte-identical.
