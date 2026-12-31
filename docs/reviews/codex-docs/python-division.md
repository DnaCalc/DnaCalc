# A Python worksheet function that divides by zero returns a different error than the guide promises

**Confusion for callers that check for a specific cell error.** Python 3.14.4, Linux x64, `libraries-v0.3.1` at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guide at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. In an empty directory install the wheel as in `docs/guide/libraries/python.md`.
2. Follow “A function of your own” with a per-item price function. Run this in a new Python process.

```python
import dnacalc
engine = dnacalc.Engine()

@engine.function
def EACH(amount: float, items: float):
    return amount / items

book = engine.new_workbook()
book["A1"] = "=EACH(100,0)"
print(book["A1"], type(engine.failure).__name__)
book["A2"] = "=EACH(100,4)"
print(book["A2"])
engine.close()
```

**Observed** — The program prints `#DIV/0! ZeroDivisionError`, then `25.0`. A separate function raising ValueError did return `#VALUE!`.

**Expected** — The guide says “An exception gives `#VALUE!`”. The installed decorator’s own documentation correctly singles out division by zero. The guide should mention the exception so readers checking a returned value can handle both errors.

**Reproduction** — 2/2 fresh directories and Python processes.
