from dnacalc import Engine

with Engine() as e:
    b = e.new_workbook()
    sheets = b.application.ActiveWorkbook.Worksheets
    for name,price in [("W",15),("南",150),("South",150)]:
        sheets.call("Add").Name = name
        b[f"'{name}'!A2"] = "Bulk order"
        b[f"'{name}'!B2"] = f"=10*{price}"
    sheets.get("Item","Sheet1").call("Activate")
    b["A1:E1"] = [["Depot","Order","Sample","Sheet","Check"]]
    for row,name in enumerate(["W","南","South"],2):
        b[f"A{row}"] = ["West","South","Alias"][row-2]
        b[f"B{row}"] = f"='{name}'!B2"
        b[f"C{row}"] = f"""=FORMULA_OF("'{name}'!B2")"""
        b[f"D{row}"] = f"=FORMULATEXT('{name}'!B2)"
        b[f"E{row}"] = f'=IF(EXACT(C{row},D{row}),"MATCH","CHECK")'
    b["A6:E6"] = [["Depot","Order","Billed","Short",""]]
    b["A7"] = "South"
    b["B7"] = "=B3"
    b["D7"] = "=B7-C7"
    cells = lambda address: b.application.get("Range",address)
    cells("A1:E7").ColumnWidth = 14
    cells("B7:D7").NumberFormat = "#,##0.00"
    cells("A1:E1").Font.Bold = True
    cells("A6:E7").Font.Bold = True
    b.save("depots.xlsx")
