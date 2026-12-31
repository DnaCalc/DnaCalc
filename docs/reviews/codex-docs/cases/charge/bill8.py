import dnacalc

with dnacalc.Engine() as engine:
    for style in ["Text", "General"]:
        book = engine.new_workbook()
        book["A1:C3"] = [["Units", "Price", "Charge"], [2, 50, 100], [3, 75, None]]
        book["C4"] = "=SUM(C2:C3)"
        if style == "Text":
            book.application.get("Range", "C3").NumberFormat = "@"
        book.save(style + ".xlsx")

for style in ["Text", "General"]:
    with dnacalc.Engine() as engine:
        book = engine.open_workbook(style + ".xlsx")
        print(style, book.application.get("Range", "C3").NumberFormat)
        book["C3"] = "=A3*B3"
        print("After assignment", book["C3:C4"])
        book.save("python-" + style + ".xlsx")
    with dnacalc.Engine() as check:
        copy = check.open_workbook("python-" + style + ".xlsx")
        copy.calculate(True)
        print("Reopened", copy["C3:C4"])
        copy.application.get("Range", "C3").NumberFormat = "General"
        print("Changed format", copy["C3:C4"])
        copy["C3"] = "=A3*B3"
        print("Assigned again", copy["C3:C4"])
