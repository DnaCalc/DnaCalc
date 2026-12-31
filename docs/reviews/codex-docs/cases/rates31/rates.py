"""Two sales at the same rate. Start with all rates shown to two decimals."""
from dnacalc import Engine, Missing

for kind in ("sales", "table"):
    with Engine(locale="en-US") as engine:
        book = engine.new_workbook()
        book["A1:B5"] = [["Rate","Sales"], [0.15,150], [0.16,200], [0.17,300], [0.15,65]]
        book["A6:A8"] = ["Visible", "At 15%", "Count"]
        book["B6"] = "=SUBTOTAL(109,B2:B5)"
        book["B7"] = "=SUMIF(A2:A5,15%,B2:B5)"
        book["B8"] = "=SUBTOTAL(102,B2:B5)"
        app = book.application
        app.get("Range","A1:B8").ColumnWidth = 16
        app.get("Range","A2:A5").NumberFormat = "0.00%"
        area = app.get("Range","A1:B5")
        if kind == "sales":
            area.call("AutoFilter")
        else:
            app.ActiveSheet.ListObjects.call("Add",1,area,Missing,1)
        book.calculate(True)
        print(kind, book["B6:B8"])
        book.save(kind+".xlsx")
