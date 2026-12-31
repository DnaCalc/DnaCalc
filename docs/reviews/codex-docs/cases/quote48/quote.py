"""Compare three assignments to the protected payment on the loan example."""
from dnacalc import Engine, ExcelError

for case in ("number", "formula", "range", "input"):
    with Engine() as engine:
        book = engine.open_workbook("loan.xlsx")
        target = "B1" if case == "input" else "B4"
        cell = book.application.get("Range", target)
        print(case, target, cell.Locked)
        try:
            if case == "range":
                cell.Formula = "=250000+25000"
            elif case == "number":
                book[target] = 275000
            else:
                book[target] = "=250000+25000"
        except ExcelError as why:
            print(why)
        book.calculate(True)
        print(book["B1"], book.formula("B4"), book["B4"], book["B5"])
        book.save("py-" + case + ".xlsx")
