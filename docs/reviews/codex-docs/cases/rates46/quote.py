from dnacalc import Engine

for locale in ("de-DE", "en-ZA", "fr-FR", "en-US"):
    with Engine(locale=locale) as engine:
        book = engine.new_workbook()
        def cell(address):
            return book.application.get("Range", address)

        book["A1:E1"] = [["Route", "Original", "Text to Value2", "Entered", "Number"]]
        book["A2:B3"] = [["Amount", 250000], ["Months", 240]]
        cell("A1:E9").ColumnWidth = 17
        for row, fmt in [(4, "0.000%"), (7, "0.00%")]:
            book[f"A{row}:A{row+2}"] = ["Rate", "Monthly", "Is number"]
            book[f"B{row}"] = 0.0925
            cell(f"B{row}:E{row}").NumberFormat = fmt
            cell(f"B{row+1}:E{row+1}").NumberFormat = "#,##0.00"
            shown = cell(f"B{row}").Text
            cell(f"C{row}").Value2 = shown
            book.enter(f"D{row}", shown)
            cell(f"E{row}").Value2 = cell(f"B{row}").Value2
            for c in "BCDE":
                book[f"{c}{row+1}"] = f"=ROUND(PMT({c}{row}/12,$B$3,-$B$2),2)"
                book[f"{c}{row+2}"] = f"=ISNUMBER({c}{row})"
            print(locale, shown, book[f"B{row}:E{row+2}"])
        book.calculate(True)
        book.save(locale + ".xlsx")
