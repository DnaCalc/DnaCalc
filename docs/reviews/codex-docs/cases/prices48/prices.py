"""Make two price lists for PDF review and two controls."""
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    sheet = book.application.ActiveSheet
    book["A1:D3"] = [["Product", "Price", "Cost", "Margin"],
                     ["Blue", 750, 250, None], ["Red", 200, 175, None]]
    book["D2"] = "=B2-C2"
    book["D3"] = "=B3-C3"
    sheet.get("Range", "A1:D3").ColumnWidth = 15
    sheet.get("Range", "C1:D3").EntireColumn.Hidden = True
    book.calculate(True)
    book.save("old.xlsx")

for tag in ["book", "area", "price"]:
    with Engine() as engine:
        book = engine.open_workbook("old.xlsx")
        sheet = book.application.ActiveSheet
        if tag == "price":
            book["B2"] = 775
        else:
            sheet.get("Range", "C1:D3").EntireColumn.Hidden = False
            if tag == "area":
                sheet.PageSetup.PrintArea = "$A$1:$B$3"
        book.calculate(True)
        book.save(tag + ".xlsx")

for branch in ["North", "South"]:
    with Engine() as engine:
        book = engine.new_workbook()
        sheet = book.application.ActiveSheet
        book["A1:C5"] = [["Branch", "Product", "Price"], ["North", "Blue", 750],
                         ["South", "Blue", 700], ["North", "Red", 200], ["South", "Red", 250]]
        book["A6"] = "Total"
        book["C6"] = "=SUBTOTAL(109,C2:C5)"
        sheet.get("Range", "A1:C6").ColumnWidth = 15
        sheet.get("Range", "A1:C5").call("AutoFilter", 1, branch)
        book.calculate(True)
        book.save(branch + ".xlsx")
