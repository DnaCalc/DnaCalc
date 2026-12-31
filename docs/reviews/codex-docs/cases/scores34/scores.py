from dnacalc import Engine

for locale, mask in [("de-DE", "0,00"), ("en-US", "0.00")]:
    with Engine(locale=locale) as engine:
        @engine.function
        def RATE_FOR(score: float):
            return 0.0925 if score >= 700 else 0.115

        book = engine.new_workbook()
        book["A1:H1"] = [["Score", "Export", "Check", "Text rate", "From text",
                          "Via VALUE", "Numeric", "Control"]]
        book["A2:A4"] = [640, 700, 712]
        for n in range(2, 5):
            for column, formula in zip("BCDEFGH", [
                f'TEXT(A@,"{mask}")', "VALUE(B@)", "RATE_FOR(B@)",
                "PMT(D@/12,240,-250000)", "PMT(RATE_FOR(C@)/12,240,-250000)",
                "PMT(RATE_FOR(A@)/12,240,-250000)",
                "PMT(IF(A@>=700,0.0925,0.115)/12,240,-250000)"]):
                book[column+str(n)] = "=" + formula.replace("@", str(n))
        app = book.application
        app.get("Range", "A1:H4").ColumnWidth = 14
        app.get("Range", "D2:D4").NumberFormat = "0.00%"
        app.get("Range", "E2:H4").NumberFormat = "#,##0.00"
        book.calculate(True)
        print(locale, book["A2:H4"])
        book.save("py-" + locale + ".xlsx")
