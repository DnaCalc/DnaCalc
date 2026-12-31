import numpy as np
from dnacalc import Engine
from dnacalc.functions import STDEV_S

amounts = np.array([150, 250, 75], dtype=np.int64)
def test(label, operation):
    try:
        result = operation()
        print(label, result)
    except Exception as why:
        print(label, type(why).__name__, str(why))

for kind in (np.float64, np.longdouble):
    sample = np.array([2, 4, 4, 5], dtype=kind)
    test(kind.__name__, lambda: STDEV_S(sample))
    test("as floats", lambda: STDEV_S([float(n) for n in sample]))

def run(engine, book):
    @engine.function
    def COUNT_RECEIVED(paid: np.ndarray):
        return np.sum(paid)
    @engine.function
    def PAID_COUNT(paid: np.ndarray):
        return int(np.sum(paid))

    book["A1:C1"] = [["Amount", "Paid", "Single"]]
    book["B2:B4"] = [True, False, True]
    book["A2:A4"] = amounts
    test("whole array", lambda: engine.SUM(amounts))
    test("first amount", lambda: engine.SUM(amounts[0]))
    test("Python integer", lambda: engine.SUM(int(amounts[0])))
    def one():
        book["C2"] = amounts[0]
    test("write one", one)
    book["C3"] = int(amounts[0])
    book["D1:F1"] = [["NumPy count", "With int", "Sheet"]]
    book["D2"] = "=COUNT_RECEIVED(B2:B4)"
    book["E2"] = "=PAID_COUNT(B2:B4)"
    book["F2"] = "=COUNTIF(B2:B4,TRUE)"
    book.calculate(True)
    print(book["A2:C4"],book["D2:F2"], repr(engine.failure))
    book.save("paid.xlsx")
    again=engine.open_workbook("paid.xlsx")
    again.calculate(True)
    print("reopened",again["D2:F2"])

with Engine() as e:
    run(e,e.new_workbook())
