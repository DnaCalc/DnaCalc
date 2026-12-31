from dnacalc import Engine

with Engine(locale="fi-FI") as engine:
    b = engine.new_workbook()
    b["A1:F1"] = [["Shift", "Start", "Finish", "Readings", "Hours", "Pay"]]
    b["A2:A3"] = ["Recorded", "Transferred"]
    b["B2:C2"] = [[engine.TIME(22,45,0), engine.TIME(6,15,0)]]
    b.application.get("Range", "A1:F3").ColumnWidth = 14
    b.application.get("Range", "B2:C3").NumberFormat = "hh:mm"
    for i in (2,3):
        b[f"D{i}"] = f"=COUNT(B{i}:C{i})"
        b[f"E{i}"] = f"=ROUND(MOD(C{i}-B{i},1)*24,2)"
        b[f"F{i}"] = f"=E{i}*75"
    b.calculate(True)
    b.save("night.xlsx")
