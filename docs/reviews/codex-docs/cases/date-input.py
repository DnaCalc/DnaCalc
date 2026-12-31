import datetime
import dnacalc

engine = dnacalc.Engine(now=datetime.datetime(2026, 12, 24, 9, 30))
for file in ("standard.xlsx", "epoch.xlsx"):
    book = engine.open_workbook(file)
    book["A1"] = datetime.date(2026, 12, 24)
    book["B1"] = "=DATE(2026,12,24)"
    book["C1"] = "=TODAY()"
    book["D1"] = '=TEXT(A1,"yyyy-mm-dd")'
    book["E1"] = "=A1-B1"
    print(file, book["A1:E1"])
    book.save("saved-" + file)
    print("reopened", engine.open_workbook("saved-" + file)["A1:E1"])
engine.close()
