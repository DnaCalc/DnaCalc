from dnacalc import Engine

with Engine(locale="fi-FI") as engine:
    book = engine.new_workbook()
    book["A1:B1"] = [["Delivery", "Arrival"]]
    book["A2:A5"] = ["Milk", "Tea", "Rice", "Bread"]
    book["A6:A8"] = ["Times", "By 09:00", "Bonus"]
    for row, time in enumerate(["8:30", "8:15", "8:00", "9:15"], 2):
        book.enter(f"B{row}", time)
    book["B6"] = "=COUNT(B2:B5)"
    book["B7"] = '=COUNTIF(B2:B5,"<="&TIME(9,0,0))'
    book["B8"] = "=B7*25"
    book.application.get("Range", "A1:B8").ColumnWidth = 20
    print(book["A1:B8"])
    book.save("arrivals.xlsx")
