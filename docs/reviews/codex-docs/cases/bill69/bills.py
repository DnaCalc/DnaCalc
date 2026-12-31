from pathlib import Path
import os
from dnacalc import Engine, Missing

for mode in ("daily", "lines", "amounts", "north", "hidden"):
    Path(mode).mkdir(exist_ok=True)
    os.chdir(mode)
    with Engine() as engine:
        orders = engine.new_workbook()
        orders["A1:C7"] = [
            ["Item", "Amount", "Branch"],
            ["Milk", 100, "North"], ["Tea", 150, "South"],
            ["Monday", None, None],
            ["Bread", 75, "North"], ["Rice", 80, "South"],
            ["Tuesday", None, None],
        ]
        if mode == "daily":
            orders["B4"] = "=SUBTOTAL(9,B2:B3)"
            orders["B7"] = "=SUBTOTAL(9,B5:B6)"
        elif mode == "amounts":
            orders["A4:B4"] = [["Delivery", 250]]
            orders["A7:B7"] = [["Insurance", 155]]
        elif mode == "lines":
            orders["A4"] = orders["A7"] = None
        app = orders.application
        app.get("Range", "A1:C9").ColumnWidth = 16
        if mode == "north":
            app.get("Range", "A1:C7").call("AutoFilter", 3, "North")
        if mode == "hidden":
            for row in ("B3", "B6"):
                app.get("Range", row).EntireRow.Hidden = True
        orders["A9"] = "Total"
        orders["B9"] = "=SUBTOTAL(109,B2:B7)"
        app.get("Range", "A9:B9").Font.Bold = True
        sheet = app.ActiveWorkbook.Worksheets.call("Add", Missing, app.ActiveSheet)
        sheet.Name = "Check"
        orders["Check!A1"] = "=SUBTOTAL(109,Sheet1!B2:B7)"
        app.ActiveWorkbook.Worksheets.get("Item", "Sheet1").call("Activate")
        orders.calculate(True)
        orders.save("Orders.xlsx")
    with Engine() as engine:
        source = engine.open_workbook("Orders.xlsx")
        source.calculate(True)
        invoice = engine.new_workbook()
        invoice["A1:A6"] = ["Invoice", "Subtotal 109", "Subtotal 9", "Aggregate", "Source total", "Difference"]
        invoice["B2"] = "=SUBTOTAL(109,'[Orders.xlsx]Sheet1'!B2:B7)"
        invoice["B3"] = "=SUBTOTAL(9,'[Orders.xlsx]Sheet1'!B2:B7)"
        invoice["B4"] = "=AGGREGATE(9,1,'[Orders.xlsx]Sheet1'!B2:B7)"
        invoice["B5"] = "='[Orders.xlsx]Sheet1'!B9"
        invoice["B6"] = "=B2-B5"
        invoice.application.get("Range", "A1:B6").ColumnWidth = 18
        invoice.application.get("Range", "A2:B2").Font.Bold = True
        invoice.calculate(True)
        print(mode, source["Sheet1!B9"], source["Check!A1"], invoice["B2:B6"])
        invoice.save("Invoice.xlsx")
    os.chdir("..")
