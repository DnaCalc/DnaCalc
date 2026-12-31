from dnacalc import Engine, ExcelError

calls = []
with Engine() as engine:
    @engine.function
    def RATE_FOR(score: float):
        calls.append(score)
        return 0.0925 if score >= 700 else 0.115

    book = engine.open_workbook("loan.xlsx")
    for score in (640, 712):
        book["B3"] = score
        book["D1"] = "=RATE_FOR(B3)"
        book["D2"] = "=PMT(D1/12,B2,-B1)"
        print(score, book["B4:B5"], book["D1:D2"])
        assert book["B4"] == book["D2"]
        for cell in ("B4", "B5", "D1", "D2"):
            before = len(calls)
            try:
                steps = book.steps(cell)
                print(cell, [(s.text, s.value) for s in steps])
            except ExcelError as why:
                print(cell, why)
            print("Extra calls", len(calls) - before)

        preview = engine.formula(book.formula("B4"))
        preview["B1:B3"] = book["B1:B3"]
        before = len(calls)
        print("Standalone", [(s.text, s.value) for s in preview.steps])
        print("Extra calls", len(calls) - before)
