from dnacalc import Engine

for locale, pattern in [("de-DE", "TT MMMM JJJJ"), ("en-GB", "dd mmmm yyyy")]:
    with Engine(locale=locale) as engine:
        book = engine.new_workbook()
        book["A1:G1"] = [["Invoice", "Amount", "Cutoff", "Count", "Due", "DATEVALUE", "By date"]]
        dates = [engine.DATE(2028, m, 24) for m in range(1, 13)]
        amounts = [m * 100 for m in range(1, 13)]
        book["A2:A13"] = dates
        book["B2:B13"] = amounts
        app = book.application
        app.get("Range", "A1:G1").ColumnWidth = 10
        app.get("Range", "C1").ColumnWidth = 21
        app.get("Range", "A2:A13").NumberFormat = "dd/mm/yyyy"
        for i in range(2, 14):
            book[f"C{i}"] = f'=TEXT(A{i},"{pattern}")'
            book[f"D{i}"] = f'=COUNTIF(A2:A13,"<="&C{i})'
            book[f"E{i}"] = f'=SUMIFS(B2:B13,A2:A13,"<="&C{i})'
            book[f"F{i}"] = f'=SUMIFS(B2:B13,A2:A13,"<="&DATEVALUE(C{i}))'
            book[f"G{i}"] = f'=SUMIFS(B2:B13,A2:A13,"<="&A{i})'
        book.calculate(True)
        for i in range(2, 14):
            label = book[f"C{i}"]
            preview = engine.formula(book.formula(f"E{i}"))
            preview["A2:A13"] = dates
            preview["B2:B13"] = amounts
            preview[f"C{i}"] = label
            print(locale, book[f"C{i}:G{i}"], engine.DATEVALUE(label), preview.problems,
                  preview.value, book.steps(f"E{i}")[-1].value)
        book.save(locale + ".xlsx")
