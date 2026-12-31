from dnacalc import Engine
for name in ("marked", "visible", "direct", "flag"):
    with Engine() as engine:
        book = engine.new_workbook()
        sheet = book.application.ActiveSheet
        book["A1:C4"] = [["Service", "List", "Charge"], ["Delivery", 75, None],
                         ["Assembly", 150, None], ["Due", None, None]]
        sheet.get("Range", "A1:C4").ColumnWidth = 16
        book["C2"] = "=B2"
        sheet.get("Range", "B3").Font.Strikethrough = name != "visible"
        if name == "flag":
            book["A6:B6"] = [["Cancelled", True]]
            sheet.Names.call("Add", "Cancelled", "=$B$6")
        else:
            sheet.Names.call("Add", "Cancelled", "=GET.CELL(23,$B$3)")
        book["C3"] = "=IF(Cancelled,0,B3)" if name == "direct" else "=IF(IFERROR(Cancelled,FALSE),0,B3)"
        book["C4"] = "=SUM(C2:C3)"
        book.calculate(True)
        print(name,book["C2:C4"])
        book.save(name+".xlsx")
