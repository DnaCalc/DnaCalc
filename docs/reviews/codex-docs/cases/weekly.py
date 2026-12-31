from dnacalc import Engine

with Engine() as engine:
    b = engine.new_workbook()
    b["B1:B3"] = [100, 200, 300]
    b["X1"] = 75
    formulas = ["=LET(x,B1,y,B3,SUM(x:y))",
                "=LET(x,B1,y,B3,SUM((x):(y)))",
                "=LET(first,B1,last,B3,SUM(first:last))"]
    for row, text in enumerate(formulas, 1):
        f = engine.formula(text)
        f["B1:B3"] = b["B1:B3"]
        f["X1"] = b["X1"]
        b[f"D{row}"] = text
        print(text, f.problems, f.reads, f.value, b[f"D{row}"])
        f["X1"] = 85
        print("Other expense changed, preview", f.value)
    b["X1"] = 85
    b.save("weekly-py.xlsx")
with Engine() as check:
    b = check.open_workbook("weekly-py.xlsx")
    b.calculate(True)
    print("Reopened", b["D1:D3"])
