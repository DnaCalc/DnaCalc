from dnacalc import Engine

for name, total in [("invoice", 10), ("gap", 11)]:
    with Engine() as engine:
        book = engine.new_workbook()
        sheet = book.application.ActiveSheet
        book["A1"] = "Invoice"
        book["A2:B3"] = [["Deposit", 150], ["Pay now", None]]
        book["A5:C9"] = [["Charge", "Order", "Branch"], [750, "Milk", "North"],
                         [2600, "Juice", "South"], [2250, "Tea", "North"],
                         [1500, "Bread", "North"]]
        sheet.get("Range", "A5:C9").call("AutoFilter", 3, "North")
        book[f"A{total}"] = "=SUBTOTAL(109,A6:A9)"
        book[f"B{total}"] = "Total"
        book["B3"] = f"=A{total}-B2"
        book["E1:F1"] = [["North", "South"]]
        for column in ("E", "F"):
            book[column + "2"] = f"=SUMIF(C6:C11,{column}1,A6:A11)-B2"
        sheet.get("Range", "A1:F11").ColumnWidth = 17
        sheet.get("Range", "A1:F11").RowHeight = 21
        sheet.PageSetup.PrintArea = "$A$1:$C$11"
        book.calculate(True)
        print(name, book["B3"], book["E2:F2"])
        book.save(name + ".xlsx")
