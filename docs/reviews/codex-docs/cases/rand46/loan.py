from dnacalc import Engine

for locale in ["en-ZA", "en-GB", "de-DE", "en-US"]:
    with Engine(locale=locale) as engine:
        book = engine.new_workbook()
        book["A1:B6"] = [["Loan", 250000], ["Months", 240], ["Rate", 0.0925],
                         ["Payment", None], ["Copy", None], ["Statement", None]]
        book["B4"] = "=PMT(B3/12,B2,-B1)"
        book["B5"] = "=B4"
        book["B6"] = "=DOLLAR(B4,2)"
        book.application.get("Range", "A1:B6").ColumnWidth = 20
        book.calculate(True)
        book.save(locale + ".xlsx")
