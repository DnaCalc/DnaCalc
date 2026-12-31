# A Python function that counts two payments with NumPy saves #VALUE!

**Dead end for Python imports and custom functions.** Linux x64, Python 3.14.4, NumPy 2.3.5, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Python guide at `8c25b1dd741f06bb030307e07819aa06b5cf5530`.

1. Start in a fresh directory with NumPy available. Install the released wheel with `pip install ./dnacalc-*-py3-none-manylinux_2_28_x86_64.whl` as in `docs/guide/libraries/python.md`. Run [tally.py](cases/tally29/tally.py) with `python3 tally.py`.
2. Compare the guide's STDEV_S on 2, 4, 4, 5 using NumPy float64 and longdouble arrays. Then pass an int64 array containing 150, 250, 75 to SUM and write it to A2:A4. Try both calls with its first item alone, writing to C2. Repeat using Python's int conversion at C3.
3. Mark the first and third rows paid with TRUE, FALSE, TRUE in B2:B4. Use the wheel's documented `np.ndarray` parameter annotation in two worksheet functions. D2 returns the result of `np.sum(paid)`. E2 returns `int(np.sum(paid))`. F2 checks with COUNTIF.
4. Read the saved and reopened counts. With linux-v0.3.0 run `dnacalc text paid.xlsx` on the [saved file](cases/tally29/paid.xlsx) to see the stored results without recalculating outside Python.

**Observed** — The integer column totals 475. Both single-item calls fail with `TypeError: 'int' object is not iterable`. C2 remains empty. Converting that same item with int gives 150 in both calls. The worksheet saves **#VALUE!, 2, 2**. The engine retains the same TypeError for D2. The float64 array gives the guide's 1.2583057392117916, while the longdouble array raises a TypeError saying numpy.longdouble is not iterable.

**Expected** — The guide says a NumPy array can stand in for a list. Readers need to know which element types work and what to return from a NumPy calculation. The wrapper accepts the whole int64 column but treats its first item and the NumPy count as collections. Use Python int for these small integer results and ordinary floats for the guide's sample. Converting higher precision values to float can lose precision.

**Reproduction** — 2/2 independent directories, Python processes and newly created workbooks. Both copies were byte-identical. The registered functions remained available during reopening.
