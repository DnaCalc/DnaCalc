import dnacalc

for merged in (True, False):
    with dnacalc.Engine() as engine:
        book = engine.new_workbook()
        book["A1:C2"] = [["Budget", "April", "May"], ["Rent", None, None]]
        book["A3"] = "Total"
        if merged:
            book.application.get("Range", "B2:C2").call("Merge")
        book["B3"] = "=SUM(B2:C2)"
        book.save("Budget.xlsx" if merged else "Separate.xlsx")
