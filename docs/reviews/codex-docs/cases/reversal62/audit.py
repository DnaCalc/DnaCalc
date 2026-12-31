from dnacalc import Engine
from dnacalc.functions import SUMIF, AVERAGEIF

for file, reversal in [("returned", -300), ("partial", -100), ("kept", 0)]:
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:B5"] = [["Account", "Receipt"], ["North", 950], ["South", 300],
                         ["North", 700], ["South", reversal]]
        book["D1"] = "South"
        book["C2:F2"] = [["Measure", "Sheet", "From steps", "From range"]]
        app = book.application
        app.get("Range", "A1:F8").ColumnWidth = 12
        app.get("Range", "C1").ColumnWidth = 18
        for i, (func, name) in enumerate([(SUMIF, "SUMIF"), (AVERAGEIF, "AVERAGEIF")]):
            for j, address in enumerate(["B2:B3", "B2:B5"]):
                row = str(3 + 2*i + j)
                book["C"+row] = name + (" short" if j == 0 else " full")
                expr = f"={name}(A2:A5,D1,{address})"
                book["D"+row] = expr
                steps = book.steps("D"+row)
                print(file, expr, book["D"+row])
                for step in steps:
                    print("  " * step.depth + step.text, "=", step.value)
                inputs = [s for s in steps if s.depth == 1]
                book["E"+row] = func(*(s.value for s in inputs))
                book["F"+row] = app.WorksheetFunction.call(
                    name, *(app.get("Range", s.text) for s in inputs))
                preview = engine.formula(expr)
                preview["A2:B5"] = book["A2:B5"]
                preview["D1"] = book["D1"]
                print("Read", preview.reads, "Sheet and checks", book["D"+row+":F"+row])
        book["C8"] = "Due on 300"
        for col in "DEF":
            book[col+"8"] = "=300-" + col + "3"
        print("Due", book["D8:F8"])
        book.save(file+".xlsx")
