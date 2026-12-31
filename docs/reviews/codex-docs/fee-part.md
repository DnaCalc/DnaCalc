# Asking which fee went into a total of 120 can show 85 instead of 20

**Confusion when explaining a charge.** The calculation is correct. Linux x64, Python and Node libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. In a new directory install the release wheel or npm package as in `docs/guide/libraries/python.md` or `javascript.md`. Run [fee-part.py](cases/fee-part.py) with `python3 fee-part.py` or [fee-part.mjs](cases/fee-part.mjs) with `node fee-part.mjs`.
2. Use the guide's named formula inputs to give `fee` a standard value of 85. Put 100 in A1. Set a special fee for this order with `=LET(fee,20,A1+fee)`.
3. Find the calculation step for `fee`. Compare the step's value with `part(step.text)` and check the whole addition. Then change only the **first** spelling to `FEE`. Finally try `=A1+fee` without LET.

| Formula | Total | Step for fee | Asking by step text |
|---|---:|---:|---:|
| `=LET(fee,20,A1+fee)` | 120 | 20 | **85** |
| `=LET(FEE,20,A1+fee)` | 120 | 20 | 20 |
| `=A1+fee` | 185 | 85 | 85 |

**Observed** — Asking about the entire addition gives the right total each time. In the first formula the step starts at position 15. The text search goes to position 5, where LET introduces the name. JavaScript gives 20 when also passed the step's start.

**Expected** — Both packages describe `part` as inspecting a piece of the formula like F9. A reader following “How a value came about” needs to know that asking by text takes the first exact spelling, even in a declaration. That can return a value never used in this bill. This appears to be an ambiguity of the shortcut. Use the step's own value or in JavaScript pass its position too. The Python shortcut only takes text.

**Reproduction** — 2/2 fresh folders, processes and engines per language. All three formulas and the position check gave the same results each time.
