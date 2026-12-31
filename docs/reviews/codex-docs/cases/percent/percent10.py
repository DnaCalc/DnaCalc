import dnacalc

for entry, filename in [("12", "python-bare.xlsx"), ("12%", "python-sign.xlsx")]:
    with dnacalc.Engine() as engine:
        book = engine.open_workbook("percent.xlsx")
        book.enter("B3", entry)
        print(entry, book["B3"], round(book["B4"], 2))
        book.save(filename)
