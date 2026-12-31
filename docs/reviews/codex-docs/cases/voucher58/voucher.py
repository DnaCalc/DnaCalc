from dnacalc import Engine

for locale in ("de-DE", "en-GB", "nl-NL", "fr-FR", "en-US", "en-ZA", "es-ES", "it-IT"):
    with Engine(locale=locale) as engine:
        book = engine.new_workbook()
        book["A1:F1"] = [["Voucher", "Issued", "Redeemed", "Left", "Unknown", "By value"]]
        values = [50, 150, 250, 1200]
        book["A2:A5"] = ["Red", "Blue", "Green", "Gold"]
        book["B2:B5"] = values
        book.application.get("Range", "A1:F1").ColumnWidth = 13
        for i, amount in enumerate(values, 2):
            label = engine.DOLLAR(amount, 2)
            book[f"C{i}"] = label
            book[f"D{i}"] = f'=IF(COUNTIFS(C2:C5,B{i})=0,B{i},0)'
            book[f"E{i}"] = f'=IF(COUNTIFS(B2:B5,C{i})=0,VALUE(C{i}),0)'
            book[f"F{i}"] = f'=IF(COUNTIFS(B2:B5,VALUE(C{i}))=0,VALUE(C{i}),0)'
        book["A6"] = "Total"
        for col in "BDEF":
            book[col+"6"] = f"=SUM({col}2:{col}5)"
        book.calculate(True)
        for i, amount in enumerate(values, 2):
            label = book[f"C{i}"]
            print(locale, label, engine.VALUE(label),
                  engine.COUNTIFS(book["C2:C5"], amount), engine.COUNTIFS(values, label),
                  engine.SUMIFS(values, values, label), engine.MINIFS(values, values, label),
                  engine.MAXIFS(values, values, label), book[f"D{i}:F{i}"])
        print(locale, book["A6:F6"])
        book.save(locale + ".xlsx")
