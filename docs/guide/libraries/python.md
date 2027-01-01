# DNA Calc for Python

Excel's functions, formulas and workbooks in Python, without Excel. It needs Python 3.10 or later and no other package.
[What holds in every language](https://github.com/DnaCalc/DnaCalc/blob/master/docs/guide/libraries/README.md) is on its own page.

Download the wheel for your system from the [Releases page](https://github.com/DnaCalc/DnaCalc/releases):

```sh
pip install ./dnacalc-*-py3-none-manylinux_2_28_x86_64.whl
```

## Functions

```python
from dnacalc.functions import PMT, XLOOKUP, STDEV_S

print(round(PMT(0.0925 / 12, 240, -250_000), 2))
print(XLOOKUP("milk", ["bread", "milk"], [18.5, 21.99]))
print(STDEV_S([2, 4, 4, 5]))
```

```text
2289.67
21.99
1.2583057392117916
```

A point in a function's name is written `_`. A flat list is one column; a list of lists is rows. A NumPy array
or a pandas column can stand where a list can, with dates and all kinds of numbers. A number is a double in the end, so a
`longdouble` loses its extra digits, and a missing date (`NaT`) is an empty cell. A date and time with a time zone is refused,
because a cell has none: choose the zone, and leave it out with `at.astimezone(zone).replace(tzinfo=None)`.

`Missing` is an argument left out between two commas. At the end it stands for the last comma, as in `=MATCH(5, A1:A9, )`, which looks
for the exact value; `MATCH(5, values)` does not.

## Settings

```python
import datetime
import dnacalc

engine = dnacalc.Engine(locale="de-DE", now=datetime.datetime(2026, 12, 24, 9, 30), seed=7, processor="amd")
print(engine.TEXT(1234.5, "#.##0,00"), engine.TEXT(engine.TODAY(), "TTTT"), engine.processor)
engine.close()
```

```text
1.234,50 Donnerstag amd
```

## A formula

Names in a formula can be given as arguments. `problems` says what is wrong, with the place in the text.

```python
engine = dnacalc.Engine()
payment = engine.formula("=PMT(rate/12, months, -amount)", rate=0.0925, months=240, amount=250_000)
print(payment.shown("#,##0.00"))

total = engine.formula("=SUM(A1:A3)*B1")
total["A1:A3"] = [1, 2, 3]
total["B1"] = 10
print(total.value, total.reads)

broken = engine.formula("=SUM(A1, (2)")
for problem in broken.problems:
    print(problem.start, problem.message)
```

```text
2,289.67
60.0 ['Sheet1!A1:A3', 'Sheet1!B1']
12 expected ')'
```

## A workbook

```python
book = engine.new_workbook()
book["A1:B3"] = [["Amount", 250_000], ["Months", 240], ["Rate", 0.0925]]
book["A4"] = "Payment"
book["B4"] = "=PMT(B3/12, B2, -B1)"
print(round(book["B4"], 2), book.formula("B4"))

book["B3"] = 0.115
print(round(book["B4"], 2))
book["D1"] = "=SORT(B1:B3)"
print(book["D1:D3"])
book.save("loan.xlsx")

again = engine.open_workbook("loan.xlsx")
print(again["A4"], round(again["Sheet1!B4"], 2))
```

```text
2289.67 =PMT(B3/12, B2, -B1)
2666.07
[[0.115], [240.0], [250000.0]]
Payment 2666.07
```

An error in a cell is a value. A call that DNA Calc refuses raises `ExcelError`.

```python
book["E1"] = "=1/0"
print(book["E1"], book["E1"] == dnacalc.CellError.DIV)
try:
    book["NoSuchSheet!A1"]
except dnacalc.ExcelError as why:
    print("refused:", why)
```

```text
#DIV/0! True
refused: "NoSuchSheet!A1" names no cells of this workbook
```

A cell that DNA Calc cannot calculate yet gives `Unsupported`, which is not an empty cell. `book.why` has the reason.

```python
book["E2"] = '=STOCKHISTORY("MSFT", 46000)'
print(book["E2"], book["E2"] is dnacalc.Unsupported, book.why("E2") is not None)
```

```text
UNSUPPORTED True True
```

## How a value came about

```python
for step in book.steps("B4"):
    print("  " * step.depth + step.text, "=", round(step.value, 4))
```

```text
    B3 = 0.115
  B3/12 = 0.0096
  B2 = 240.0
    B1 = 250000.0
  -B1 = -250000.0
PMT(B3/12, B2, -B1) = 2666.0741
```

## A function of your own

An annotation converts what the cell holds, by Excel's rules: `float`, `int`, `str`, `bool`, `datetime.date`, `datetime.datetime` or
`numpy.ndarray`. `float | None` gives `None` for an empty cell. An `int` is rounded to the nearest whole number, and from
halfway to the even one. Without an annotation the value comes as it is. An exception gives `#VALUE!`, and a division by
zero `#DIV/0!`; `engine.failure` keeps the last one, and
is `None` before there was any. It stays after a later call that succeeds, so look at the cell to know whether this call failed.

```python
@engine.function
def RATE_FOR(score: float):
    return 0.0925 if score >= 700 else 0.115

book["B3"] = "=RATE_FOR(712)"
print(book["B3"], round(book["B4"], 2))
```

```text
0.0925 2289.67
```

## Excel's object model

`application` is Excel's `Application`, and asking for it makes this workbook active. Members have Excel's names. One that takes arguments
goes through `get` for a property and `call` for a method.

```python
excel = book.application
excel.get("Range", "B4").NumberFormat = "#,##0.00"
excel.get("Range", "A1:A4").Font.Bold = True
sheet = excel.ActiveWorkbook.Worksheets.call("Add")
sheet.Name = "Notes"
print(excel.get("Range", "Sheet1!B4").Text, excel.ActiveWorkbook.Worksheets.Count)
```

```text
2,289.67 2
```

## Which functions there are

```python
known = {row[0]: row for row in engine.list()}
print(known["XLOOKUP"][1])
print(known["XLOOKUP"][2])
print([row[0] for row in engine.parameters("XLOOKUP")])
engine.close()
```

```text
XLOOKUP(lookup_value, lookup_array, return_array, [if_not_found], [match_mode], [search_mode])
The item matching a search in one array, taken from another, with a fallback and match options
['lookup_value', 'lookup_array', 'return_array', 'if_not_found', 'match_mode', 'search_mode']
```

An editor shows each function's arguments from the type information in the package. They can be given by these names too:
`engine.PMT(rate=0.01, nper=12, pv=-1000)`. A name that is a word of Python's own has an underscore behind it, `if_`.

## After closing

Closing the engine closes its workbooks and formulas. A call on one that is closed is refused.

```python
try:
    print(book["B4"])
except dnacalc.ExcelError as why:
    print("refused:", why)
```

```text
refused: the engine is closed
```
