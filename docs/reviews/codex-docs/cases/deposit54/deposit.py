from dnacalc import Engine

def make(mode):
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:B8"] = [["Amount", None], ["Months", 240], ["Rate", 0.0925],
                         ["Payment", None], ["Price", 300000], ["Deposit", 50000],
                         ["Quoted", None], ["Excess", None]]
        book["B1"] = "=B5-B6"
        book["B4"] = "=PMT(B3/12, B2, -B1)"
        book["B8"] = '=IF(ISNUMBER(B7),ROUND(B7-B4,2),"")'
        app = book.application
        app.get("Range", "A1:B1").ColumnWidth = 18
        app.get("Range", "B1:B8").NumberFormat = "#,##0.00"
        app.get("Range", "B2").NumberFormat = "0"
        app.get("Range", "B3").NumberFormat = "0.00%"
        if mode == "manual":
            app.Calculation = -4135
            app.CalculateBeforeSave = True
        book.calculate(True)
        book.save(mode + ".xlsx")

def quote(mode):
    with Engine() as engine:
        book = engine.open_workbook(("auto" if mode == "auto" else "manual") + ".xlsx")
        book["B6"] = 100000
        book["B3"] = 0.115
        if mode == "calculate":
            book.calculate()
        print(mode, "Payment", book["B4"])
        for cell in ["B1", "B4"]:
            for step in book.steps(cell):
                print(cell, step.text, step.value)
        book["B7"] = round(book.steps("B4")[-1].value, 2)
        book.save("python-" + mode + ".xlsx")
        print("Saved", book["B4"], book["B7"], book["B8"])

for mode in ["manual", "auto"]:
    make(mode)
for mode in ["manual", "calculate", "auto"]:
    quote(mode)
