"""Make two invoice templates and compare three ways to find the next workday."""
from dnacalc import Engine

for year in (1900,1904):
    with Engine() as engine:
        book = engine.new_workbook()
        app = book.application
        app.ActiveWorkbook.Date1904 = year == 1904
        book["A1:E1"] = [["Invoice","Direct","Via book","Formula","Paid"]]
        book["A2"] = "=DATE(2027,1,8)"
        book["D2"] = "=WORKDAY(A2,1)"
        book["E2"] = "=DATE(2027,1,11)"
        book["A3"] = "Late fee"
        for col in "BCD":
            book[col+"3"] = f"=IF(E2>{col}2,75,0)"
        app.get("Range","A1:E3").ColumnWidth = 18
        app.get("Range","A2:E2").NumberFormat = "ddd yyyy-mm-dd"
        book.calculate(True)
        book.save(f"bill-{year}.xlsx")

for calendar in (1900,1904):
    with Engine(date_1904=calendar==1904) as engine:
        print("Engine",calendar)
        for year in (1900,1904):
            book = engine.open_workbook(f"bill-{year}.xlsx")
            book.calculate(True)
            day = book["A2"]
            book["B2"] = engine.WORKDAY(day,1)
            app = book.application
            book["C2"] = app.WorksheetFunction.call("WorkDay",day,1)
            book.calculate(True)
            print(year,[app.get("Range",c+"2").Text for c in "ABCDE"],book["B3:D3"])
            book.save(f"py-{calendar}-{year}.xlsx")
