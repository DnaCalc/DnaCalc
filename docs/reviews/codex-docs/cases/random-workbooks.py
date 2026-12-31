import dnacalc

for settings in ({}, {"seed": 7}, {"seed": 8}):
    engine = dnacalc.Engine(**settings)
    for index in range(2):
        book = engine.new_workbook()
        book["A1"] = "=RAND()"
        book["A2"] = "=RANDBETWEEN(1,1000000)"
        book["A3"] = "=RANDARRAY(2)"
        print(settings, index, book["A1:A4"])
        book.calculate(True)
        print("recalc", book["A1:A4"])
    print("function", engine.RAND())
    engine.close()
