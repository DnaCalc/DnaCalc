# Filling in the last product label drops the Python sales total from 445 to zero

**High — a saved report omits all three sales.** Documentation gap in the Python guide at `c9239e7d044048ac07627ba47474ea29cbfec377`. Linux x64, Python 3.14.4, NumPy 2.3.5 and libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In an empty folder with NumPy available install the release wheel as in `docs/guide/libraries/python.md`. Run [labels15.py](cases/product-label/labels15.py) with `python3 labels15.py`.
2. The script uses “A function of your own” to show rows newest first. Both functions return `rows[::-1]`. NEWEST_ARRAY requests the wheel's supported `np.ndarray` parameter type. NEWEST_LIST leaves the parameter unannotated.
3. Start with Blue, Green and an empty label in A2:A4. B2:B4 contains 250, 120 and 75. Send both columns to each function. Send just the amounts to NEWEST_ARRAY as a control. Compare SUM and COUNT under the resulting columns.
4. Fill only A4 with `Red`. Check the type and values received by the functions. Save, reopen with both functions registered, calculate fully, then clear A4. To inspect the saved results separately run `dnacalc text before.xlsx` and `dnacalc text after.xlsx`.

| Amount column | [Before adding Red](cases/product-label/before.xlsx) | [After adding Red](cases/product-label/after.xlsx) | After clearing Red |
|---|---:|---:|---:|
| Source B | 445 | 445 | 445 |
| Array with labels E | 445 | **0** | 445 |
| List with labels H | 445 | 445 | 445 |
| Amounts alone J | 445 | 445 | 445 |

**Observed** — With the blank label the array contains objects, including three numbers. Completing the labels changes the whole array to Unicode text before the function runs. The saved E2:E4 hold `75.0`, `120.0` and `250.0` as strings. COUNT drops from three to zero and SUM ignores them. Both zeros persist after reopening and full calculation.

**Expected** — Reversing the rows should preserve the three amounts even when all products have labels. The guide mentions NumPy arrays and parameter conversion. It should explain that the wrapper lets NumPy infer a single type from the entire rectangle. That inference is normal NumPy behavior, but it makes an unrelated label change how numbers reach the function. Leave a mixed range unannotated to retain individual types, or send just the numeric column.

**Reproduction** — 2/2 clean local installations with fresh processes. Checked the totals and the cell types in all four saved files.
