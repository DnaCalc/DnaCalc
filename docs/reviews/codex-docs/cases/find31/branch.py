from dnacalc import Engine, Missing

for kind in ("filter", "table", "unfiltered"):
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:C4"] = [["Branch","Order","Price"], ["North",405,150],
                         ["South",410,200], ["North",410,200]]
        book["A5"] = "Total"
        book["C5"] = "=SUBTOTAL(109,C2:C4)"
        book["E1:F1"] = [["North","South"]]
        book["E2"] = '=SUMIF(A2:A4,"North",C2:C4)'
        book["F2"] = '=SUMIF(A2:A4,"South",C2:C4)'
        app = book.application
        app.get("Range","A1:F5").ColumnWidth = 14
        area = app.get("Range","A1:C4")
        if kind == "table":
            app.ActiveSheet.ListObjects.call("Add",1,area,Missing,1)
        if kind != "unfiltered":
            area.call("AutoFilter",1,"North")
        app.ActiveSheet.PageSetup.PrintArea = "$A$1:$C$5"
        book.calculate(True)
        print(kind, area.call("SpecialCells",12).Address, book["C5"],book["E2:F2"])
        book.save(kind + ".xlsx")
