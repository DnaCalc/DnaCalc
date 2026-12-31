from dnacalc import Engine, ExcelError

for mode in ("number", "range", "each"):
    path = "py-" + mode + ".xlsx"
    with Engine() as engine:
        b = engine.new_workbook()
        b["D1:D2"] = [100, 150]
        for address in ("B1", "B2", "B3"):
            b[address] = "=$D$1"
        b["B4"] = "=SUM(B1:B3)"
        try:
            if mode == "each":
                for address in ("B1", "B2", "B3"):
                    b[address] = "=$D$2"
            else:
                b["B1:B3"] = 150 if mode == "number" else "=$D$2"
        except ExcelError as error:
            print(mode, error)
        b.save(path)
    with Engine() as engine:
        b = engine.open_workbook(path)
        b.calculate(True)
        print(path, b["B1:B4"], [b.formula(a) for a in ("B1", "B2", "B3")])
