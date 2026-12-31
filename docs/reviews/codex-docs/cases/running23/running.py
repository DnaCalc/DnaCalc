from dnacalc import Engine

with Engine() as engine:
    total = engine.formula("=SUM(A1:A3)*B1")
    total["A1:A3"] = [1, 2, 3]
    total["B1"] = 10
    print(total.value, total.reads)
    print("Default cell", engine.formula("=ADDRESS(ROW(),COLUMN())").value)
    book = engine.new_workbook()
    book["A1:E1"] = [["Day", "Received", "To date", "Preview", "Placed"]]
    book["A2:A4"] = [1, 2, 3]
    book["B2:B4"] = [100, 200, 300]
    text = "=SUM(TAKE(B$2:B$4,ROW()-1))"
    for row in (2, 3, 4):
        cell = "C" + str(row)
        preview = engine.formula(text)
        preview["B2:B4"] = [100, 200, 300]
        print(cell, preview.problems, preview.reads)
        book["D" + str(row)] = preview.value
        preview.place(cell)
        book["E" + str(row)] = preview.value
        book[cell] = text
    print(book["A1:E4"])
    book.save("running.xlsx")

with Engine() as check:
    saved = check.open_workbook("running.xlsx")
    saved.calculate(True)
    print(saved["C2:E4"])
