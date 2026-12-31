import dnacalc
for filename, values in [
    ("old.xlsx", [r"Tea\nMilk", r"Qty\tPrice", "AB12"]),
    ("book.xlsx", ["Tea\nMilk", "Qty\tPrice", "AB\r12"]),
]:
    engine = dnacalc.Engine()
    book = engine.new_workbook()
    book["A1:A3"] = values
    book.save(filename)
    engine.close()
