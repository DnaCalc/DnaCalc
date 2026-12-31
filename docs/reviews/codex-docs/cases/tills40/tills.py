"""Two registers at North, one at South. Leave South's closing total alone."""
from dnacalc import Engine

for kind in ("split", "together", "hidden"):
    with Engine() as engine:
        b = engine.new_workbook()
        b["A1:D1"] = [["Branch", "Cash", "Card", "Total"]]
        north1 = ["North", 150, 50, None]
        north2 = ["North", 65, 45, None]
        south = ["South", 200, 60, 260]
        b["A2:D4"] = ([north1, north2, south] if kind == "together"
                      else [north1, south, north2])
        b["A5:A6"] = ["Reported", "North check"]
        b["D5"] = "=SUBTOTAL(109,D2:D4)"
        b["D6"] = '=SUMIF(A2:A4,"North",B2:B4)+SUMIF(A2:A4,"North",C2:C4)'
        app = b.application
        app.get("Range", "A1:D6").ColumnWidth = 16
        if kind == "hidden":
            app.get("Range", "A3").EntireRow.Hidden = True
        else:
            app.get("Range", "A1:D4").call("AutoFilter", 1, "North")
        b.calculate(True)
        b.save(kind + ".xlsx")
