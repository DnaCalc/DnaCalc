"""Make a delivery quote with a What-if Data Table. Move only the input section."""
from dnacalc import Engine, Missing

def make():
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:C3"] = [["Service", "Loads", "Each"], ["Regular", 5, 100], ["Rush", 1, 300]]
        book["A4:A5"] = ["Cost", "Limit"]
        book["B4"] = "=B2*C2+B3*C3"
        book["B5"] = 1100
        book["D1:F1"] = [["Rush loads", "Cost", "Decision"]]
        book["D3:D6"] = [1, 2, 3, 4]
        book["E2"] = "=B4"
        sheet = book.application.ActiveSheet
        def cells(area):
            return sheet.get("Range", area)
        cells("A1:F6").ColumnWidth = 13
        cells("A1:F1").Font.Bold = True
        cells("E2:E6").NumberFormat = cells("B4:B5").NumberFormat = "#,##0"
        book.calculate(True)
        cells("D2:E6").call("Table", Missing, cells("B3"))
        for row in range(3, 7):
            book[f"F{row}"] = f'=IF(E{row}<=$B$5,"ORDER","HOLD")'
        book.calculate(True)
        book.save("loads.xlsx")

def check(label):
    with Engine() as engine:
        book = engine.open_workbook("loads.xlsx")
        def cells(area):
            return book.application.get("Range", area)
        if label in ("insert", "rebuild", "reverse"):
            cells("A2:C2").call("Insert", -4121)
            if label == "rebuild":
                cells("D2:E6").call("Table", Missing, cells("B4"))
            if label == "reverse":
                cells("A2:C2").call("Delete", -4162)
        if label == "row":
            cells("A2").EntireRow.call("Insert")
        if label == "cut":
            cells("A3:C3").call("Cut", cells("A7"))
        book.calculate(True)
        print(label, cells("E5").Formula2, book["D3:F7"])
        book.save("py-" + label + ".xlsx")

if __name__ == "__main__":
    make()
    for change in ("insert", "rebuild", "row", "reverse", "cut"):
        check(change)
