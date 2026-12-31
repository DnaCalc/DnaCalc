"""Price three workshop bookings at 75 per hour, capped at eight hours per day."""
from dnacalc import Engine
import numpy as np

starts = np.array(["2026-12-01T09:00", "2026-12-02T09:00", "2026-12-03T09:00"],
                  dtype="datetime64[ns]")
ends = np.array(["2026-12-01T11:00", "2026-12-02T13:00", "2026-12-03T15:00"],
                dtype="datetime64[ns]")
elapsed = ends - starts
days = elapsed / np.timedelta64(1, "D")
print("Hours", elapsed / np.timedelta64(1, "h"))

with Engine() as engine:
    print("Days from SUM", engine.SUM(elapsed), engine.SUM(days))
    book = engine.new_workbook()
    book["A1:E1"] = [["Booking", "Imported", "Charge", "Days", "Checked"]]
    book["A2:A4"] = ["Red", "Blue", "Gold"]
    book["B2:B4"] = elapsed
    book["D2:D4"] = days
    for row in range(2, 5):
        for source, charge in [("B", "C"), ("D", "E")]:
            book[charge + str(row)] = f"=MIN(8,{source}{row}*24)*75"
    book["A5"] = "Total"
    for col in "BCDE":
        book[col + "5"] = f"=SUM({col}2:{col}4)"
    app = book.application
    app.get("Range", "A1:E5").ColumnWidth = 17
    app.get("Range", "D2:D5").NumberFormat = "0.0000"
    print("Live", book["A1:E5"])
    book.save("hours.xlsx")

with Engine() as engine:
    book = engine.open_workbook("hours.xlsx")
    book.calculate(True)
    print("Reopened", book["A1:E5"])
    for unit in ["h", "m", "s", "ms", "us"]:
        try:
            print(unit, engine.SUM(elapsed.astype(f"timedelta64[{unit}]")))
        except TypeError as error:
            print(unit, str(error))
