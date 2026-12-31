"""Check both input directions on the same tariff, with 1 to 4 rush and 3 to 5 regular loads."""
from dnacalc import Engine
from itertools import product
for transpose, change in product([False, True], ["base","down","shift","cut","row","rebuild"]):
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:C3"] = [["Service", "Loads", "Each"], ["Regular", 5, 100], ["Rush", 1, 300]]
        book["A4"] = "Cost"
        book["B4"] = "=B2*C2+B3*C3"
        book["D2"] = "=B4"
        app = book.application
        def cells(area):
            return app.get("Range", area)
        def table(regular, rush):
            if transpose:
                cells("D2:H5").call("Table", cells(rush), cells(regular))
            else:
                cells("D2:G6").call("Table", cells(regular), cells(rush))
        if transpose:
            book["D3:D5"] = [3, 4, 5]
            book["E2:H2"] = [[1, 2, 3, 4]]
        else:
            book["D3:D6"] = [1, 2, 3, 4]
            book["E2:G2"] = [[3, 4, 5]]
        book.calculate(True)
        table("B2", "B3")
        book.calculate(True)
        if change in ("down", "rebuild"):
            cells("A2:C2").call("Insert", -4121)
            if change == "rebuild":
                table("B3", "B4")
        if change == "shift":
            cells("A3:C3").call("Insert", -4121)
        if change == "cut":
            cells("A3:C3").call("Cut", cells("A7"))
        if change == "row":
            cells("A2").EntireRow.call("Insert")
        book.calculate(True)
        first = 4 if change == "row" else 3
        result = book[f"E{first}:H{first+2}" if transpose else f"E{first}:G{first+3}"]
        if transpose:
            result = list(zip(*result))
        wrong = sum(result[j-1][i-3] != i*100 + j*300 for j in range(1,5) for i in range(3,6))
        print(transpose, change, cells("E4").Formula2, wrong, "of 12", result[2][2])
