from datetime import datetime, timezone
from dnacalc import Engine

start = datetime.fromisoformat("2026-12-24T09:30:00+02:00")
end = datetime.fromisoformat("2026-12-24T08:30:00+00:00")
utc_start = start.astimezone(timezone.utc)
assert start == utc_start
print("Hours in Python", (end - start).total_seconds() / 3600)

with Engine(processor="amd") as engine:
    book = engine.new_workbook()
    book["A1:D1"] = [["Start", "End", "Hours", "Pay"]]
    book["A2"] = start
    book["B2"] = end
    book["A3:B3"] = [[start, end]]
    book["A4:B4"] = [[utc_start, end]]
    for row in (2, 3, 4):
        book[f"C{row}"] = f"=ROUND(24*(B{row}-A{row}),2)"
        book[f"D{row}"] = f"=C{row}*150"
    book.application.get("Range", "A2:B4").NumberFormat = "hh:mm"
    print("Hours and pay", book["C2:D4"])
    book.save("hours.xlsx")

with Engine(processor="amd") as engine:
    book = engine.open_workbook("hours.xlsx")
    book.calculate(True)
    print("Reopened", book["A2:D4"])
