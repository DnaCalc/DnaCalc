"""Compare the loan payoff with the explanation before and after re-entry."""
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:E1"] = [["Month", "Payoff", "One row", "All months", "Action"]]
    book["A2:A5"] = [3, 4, 5, 6]
    book["A7:B9"] = [["Borrowed", 6000], ["Annual rate", 0.12], ["Term", 6]]
    app = book.application
    app.get("Range", "A1:E9").ColumnWidth = 14
    app.get("Range", "B2:D5").NumberFormat = "#,##0.00"
    app.get("Range", "B8").NumberFormat = "0.00%"
    for col, months in [("B", "A2:A5"), ("C", "A2"), ("D", "A2:A5+0")]:
        book[col+"2"] = f'=IFERROR(ROUND(B7+CUMPRINC(B8/12,B9,B7,1,{months},0),2),"Hold")'
    book["E2"] = '=IF(ISNUMBER(B2),"Collect","Review")'
    book.calculate(True)
    book.save("review.xlsx")

for mode in ("keep", "repeat", "original"):
    with Engine() as engine:
        book = engine.open_workbook("review.xlsx")
        book.calculate(True)
        shown = book.formula("B2")
        print(mode, shown, book["B2"], book["E2"])
        for step in book.steps("B2"):
            print("  " * step.depth + step.text, "=", step.value)
        if mode == "repeat":
            book["B2"] = shown
        if mode == "original":
            book["B2"] = book.application.get("Range", "B2").Formula
        book.calculate(True)
        print(book.formula("B2"), book["B2"], book["E2"])
        book.save(mode + ".xlsx")
