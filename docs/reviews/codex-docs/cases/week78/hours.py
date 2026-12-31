"""Make two weekend cost sheets, differing only in the input chosen for the Data Table."""
from dnacalc import Engine, Missing

for name, cell in [("old", "B3"), ("book", "B2")]:
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:C3"] = [["Work", "Hours", "Hourly"], ["Weekday", 8, 75], ["Sunday", 2, 150]]
        book["A4"] = "Pay"
        book["B4"] = "=B2*C2+B3*C3"
        book["D1:E1"] = [["Sunday hours", "Pay"]]
        book["E2"] = "=B4"
        book["D3:D6"] = [2, 4, 6, 8]
        app = book.application
        def cells(address):
            return app.get("Range", address)
        cells("A1:E6").ColumnWidth = 16
        cells("B4").NumberFormat = cells("E2:E6").NumberFormat = "#,##0.00"
        book.calculate(True)
        assert cells("D2:E6").call("Table", Missing, cells(cell))
        book.calculate(True)
        print(name, cell, book["D3:E6"], cells("E3").Formula2)
        book.save(name + ".xlsx")
