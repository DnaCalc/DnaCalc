from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    cells = lambda key: book.application.get("Range", key)
    book["A9:C13"] = [["Branch", "Order", "Charge"], ["West", "Tea", 100],
                      ["West", "Milk", 700], ["East", "Coffee", 200], ["East", "Bread", 300]]
    book["D1:D2"] = ["Branch","West"]
    book["D4:D5"] = ["Branch","East"]
    book["D9:D13"] = ["Check", "All orders", "All charges", "Above", "Beside"]
    book["E10"] = "=COUNTA(B10:B13)"
    book["E11"] = "=SUM(C10:C13)"
    book["E12"] = "=SUM(C2:C5)"
    book["E13"] = "=SUM(H2:H5)"
    cells("A1:H1").ColumnWidth = 12
    cells("D1").ColumnWidth = 15
    cells("A9:D9").Font.Bold = True
    book.application.ActiveSheet.PageSetup.Orientation = 2
    book.calculate(True)
    book.save("orders.xlsx")
