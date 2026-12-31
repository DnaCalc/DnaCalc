import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:C3"] = [
        ["Label", "English", "Amount"],
        ["שכר", "Wages", 8000],
        ["רכש", "Purchases", 1500],
    ]
    book["C4"] = "=SUM(C2:C3)"
    book.save("budget.xlsx")
