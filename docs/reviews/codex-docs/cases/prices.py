import dnacalc
with dnacalc.Engine() as engine:
    calls = []
    @engine.function
    def DELTA(new, old):
        calls.append((new, old))
        return new - old

    @engine.function
    def PRICE_DELTA(new, old):
        return new - old

    print("Direct", DELTA(115, 100))
    calls.clear()
    print("Formula", engine.formula("=DELTA(115,100)").value)
    book = engine.new_workbook()
    book["A1:B1"] = [[115, 100]]
    book["C1"] = "=DELTA(A1,B1)"
    book["D1"] = "=PRICE_DELTA(A1,B1)"
    book["E1"] = "=C1*1000"
    print("Sheet", book["A1:E1"])
    book.save("prices-py.xlsx")
    print("DELTA calls", len(calls))
    print([row[0:3] for row in engine.list() if row[0] == "DELTA"])
