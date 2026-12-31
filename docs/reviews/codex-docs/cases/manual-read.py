import dnacalc
for filename in ('auto.xlsx', 'manual.xlsx'):
    engine = dnacalc.Engine()
    book = engine.open_workbook(filename)
    print(filename, round(book["B4"], 2))
    book["B3"] = 0.115
    print("after edit", book["B3"], round(book["B4"], 2), book.why("B4"))
    book.calculate()
    print("after calculate", round(book["B4"], 2))
    engine.close()
