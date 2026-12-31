# 28 February 1900 becomes 29 February when entered as a native date

**Wrong data for historical dates.** Linux x64, Python 3.14.4 and Node 25.8.1, `libraries-v0.3.1` at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guide at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. In a fresh directory install the wheel as in `docs/guide/libraries/python.md`.
2. Run the following with Python 3.

```python
import datetime, dnacalc
engine = dnacalc.Engine()
book = engine.new_workbook()
book["A1"] = datetime.date(1900, 2, 28)
book["B1"] = "=DATE(1900,2,28)"
book["C1"] = '=TEXT(A1,"yyyy-mm-dd")'
print(book["A1:C1"])
engine.close()
```

3. Repeat with 1 January and 1 March 1900, changing both dates each time.

**Observed** — A1 is 60, B1 is 59 and C1 shows 1900-02-29. January 1 gives 2 versus 1 and displays January 2. March 1 gives 61 both ways. The early dates remained wrong after save and reopen. In the JavaScript guide’s package, `toSerial(new Date(1900, 1, 28))` gives 60 and `toDate(59)` gives February 27.

**Expected** — With the ordinary calendar, native input and the library’s own DATE formula should denote the same day. The JavaScript declaration says toDate returns the date a cell with that number shows. The guides need to flag the discrepancy for dates before March 1900. This is independent of the 1904 workbook option.

**Reproduction** — 2/2 fresh Python runs and 2/2 fresh Node runs with all three dates.
