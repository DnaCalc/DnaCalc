"""Delete cancelled Tea, then correct Milk's receipt from 500 to 450."""
from dnacalc import Engine

for method in ("row", "range", "again"):
    with Engine() as engine:
        book = engine.open_workbook("bills.xlsx")
        rows = book.application.ActiveSheet.ListObjects.get("Item", "Bills").ListRows
        milk = rows.get("Item", 2)
        cells = milk.Range
        assert cells.Value2[0][0] == "Milk"
        rows.get("Item", 1).call("Delete")
        if method == "again":
            milk = rows.get("Item", 1)
        target = cells if method == "range" else milk.Range
        print(method, target.Value2[0][0], target.Address)
        target.get("Cells", 1, 5).Value2 = 450
        book.calculate(True)
        print(book["A2:E3"], book["B7"])
        book.save("receipt-" + method + ".xlsx")
