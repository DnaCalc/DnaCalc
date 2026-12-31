import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:A3"] = [100, 900, 200]
    for text in ("=SUM((A1,A3))", "=SUM(A1,A3)", "=A1+A3"):
        book["B1"] = text
        print(text, book["B1"])
        try:
            for step in book.steps("B1"):
                print(step.text, step.value)
        except dnacalc.ExcelError as error:
            print("Refused", error)
