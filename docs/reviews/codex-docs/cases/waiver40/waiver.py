from dnacalc import Engine

with Engine() as engine:
    b = engine.new_workbook()
    b["A1:F1"] = [["Trip", "Original", "Book", "Value2", "Text", "Paste"]]
    b["A2:A5"] = ["Red", "Blue", "Gold", "Green"]
    b["B2:B5"] = [125, None, None, 0]
    b["B3"] = '=IF(A3="Blue","",75)'
    b["A6"] = "Due"
    app = b.application
    def cells(address):
        return app.get("Range", address)
    cells("E2:E5").NumberFormat = "@"
    values = cells("B2:B5").Value2
    print(values)
    b["C2:C5"] = values
    cells("D2:D5").Value2 = values
    cells("E2:E5").Value2 = values
    cells("B2:B5").call("Copy")
    cells("F2:F5").call("PasteSpecial", -4163)
    for c in "BCDEF":
        b[c+"6"] = f"=SUM({c}2:{c}5)+75*SUMPRODUCT(--ISBLANK({c}2:{c}5))"
    b.save("fees.xlsx")

with Engine() as engine:
    b = engine.open_workbook("fees.xlsx")
    b.calculate(True)
    for c in "BCDEF":
        fees = b.application.get("Range", c+"2:"+c+"5")
        print(c, fees.call("SpecialCells", 4).Address, b[c+"6"])
