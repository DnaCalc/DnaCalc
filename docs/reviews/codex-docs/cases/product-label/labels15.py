import dnacalc
import numpy as np

def register(engine):
    @engine.function
    def NEWEST_ARRAY(rows: np.ndarray):
        print("array received", rows.dtype, rows.tolist())
        return rows[::-1]

    @engine.function
    def NEWEST_LIST(rows):
        return rows[::-1]

def check(book, stage):
    print(stage, book["E2:E4"], [book[c + "5"] for c in "BEHJ"])
    print("counts", [book[c + "6"] for c in "BEHJ"])

with dnacalc.Engine() as engine:
    register(engine)
    book = engine.new_workbook()
    book["A1:B4"] = [["Product","Amount"], ["Blue",250], ["Green",120], [None,75]]
    book["D1:E1"] = [["Array","Amount"]]
    book["G1:H1"] = [["List","Amount"]]
    book["J1"] = "Amount only"
    book["D2"] = "=NEWEST_ARRAY(A2:B4)"
    book["G2"] = "=NEWEST_LIST(A2:B4)"
    book["J2"] = "=NEWEST_ARRAY(B2:B4)"
    for column in "BEHJ":
        book[column + "5"] = f"=SUM({column}2:{column}4)"
        book[column + "6"] = f"=COUNT({column}2:{column}4)"
    check(book, "missing label")
    book.save("before.xlsx")
    book["A4"] = "Red"
    check(book, "all labels")
    book.save("after.xlsx")

with dnacalc.Engine() as engine:
    register(engine)
    book = engine.open_workbook("after.xlsx")
    book.calculate(True)
    check(book, "full recalculation")
    book["A4"] = None
    check(book, "label cleared")
