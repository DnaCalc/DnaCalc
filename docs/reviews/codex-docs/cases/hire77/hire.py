"""Compare the original morning hire with the scenario made from its finish time."""
from dnacalc import Engine

def setup(book, day="24 Dec 2026 ", start="07:00", end="10:00"):
    book["A1:A8"] = ["Hire", "Start", "Finish", "Hours", "Hours billed",
                     "Per hour", "Charge", "Whole-second check"]
    book["B1"] = "Morning"
    book.enter("B2", day + start)
    book.enter("B3", day + end)
    book["B4"] = "=(B3-B2)*24"
    book["B5"] = "=ROUNDUP(B4,0)"
    book["B6"] = 150
    book["B7"] = "=B5*B6"
    book["B8"] = "=ROUNDUP(ROUND(B4*3600,0)/3600,0)*B6"
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:B8").ColumnWidth = 25
    sheet.get("Range", "A1:B1").Font.Bold = True
    sheet.get("Range", "A7:B7").Font.Bold = True
    sheet.get("Range", "B2:B3").NumberFormat = "dd mmm yyyy hh:mm:ss" if day else "hh:mm:ss"
    sheet.get("Range", "B4").NumberFormat = "0.000000"
    sheet.get("Range", "B6:B8").NumberFormat = "#,##0.00"
    book.calculate(True)
    return sheet

def check(book, label):
    book.calculate(True)
    print(label, book["B3"], book["B4"], book["B5"], book["B7"], book["B8"])
    book.save(label + ".xlsx")

if __name__ == "__main__":
    with Engine() as engine:
        book = engine.new_workbook()
        sheet = setup(book)
        morning = sheet.Scenarios.call("Add", "Morning", sheet.get("Range", "B3"))
        print(morning.ChangingCells.Address, morning.Values)
        check(book, "hire")
        morning.call("Show")
        check(book, "immediate")
    for route in ("py", "typed", "later", "untouched"):
        with Engine() as engine:
            book = engine.open_workbook("hire.xlsx")
            sheet = book.application.ActiveSheet
            morning = sheet.get("Scenarios", "Morning")
            if route == "later":
                book.enter("B3", "24 Dec 2026 11:00")
                book.calculate(True)
            if route == "typed":
                book.enter("B3", "24 Dec 2026 10:00")
            elif route != "untouched":
                morning.call("Show")
            check(book, route)
