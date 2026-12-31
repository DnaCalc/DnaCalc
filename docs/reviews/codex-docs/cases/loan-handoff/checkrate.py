import dnacalc

for registered in (False, True):
    with dnacalc.Engine() as engine:
        if registered:
            @engine.function
            def RATE_FOR(score: float):
                return 0.0925 if score >= 700 else 0.115

        book = engine.open_workbook("loan.xlsx")
        print("Registered", registered, book["B4:B5"])
        if registered:
            book["B4"] = "=PMT(IFERROR(RATE_FOR(B3),0.0925)/12,B2,-B1)"
            print("With fallback", book["B4:B5"])
            book.save("fallback.xlsx")
