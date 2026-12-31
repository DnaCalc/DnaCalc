from dnacalc import Engine, CellError

with Engine() as engine:
    @engine.function
    def RATE_FOR(score: float):
        if 680 <= score < 700:
            return
        return 0.0925 if score >= 700 else 0.115

    @engine.function
    def CHECKED_RATE(score: float):
        rate = RATE_FOR(score)
        return CellError.NA if rate is None else rate

    book = engine.open_workbook("loan.xlsx")
    book.calculate(True)
    print(book["B6:H6"])
    book.save("bare-py.xlsx")
