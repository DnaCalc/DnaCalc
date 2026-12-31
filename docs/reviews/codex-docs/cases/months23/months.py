from dnacalc import Engine, Missing

months = ["Jan", "Feb", "Mar"]
rates = [15, 25, 40, 60, 60, 60, 40, 40, 40, 25, 25, 25]
text = "=units*INDEX(Sheet1!$B$2:$B$13,SHEET()-1)"

with Engine() as engine:
    book = engine.new_workbook()
    wb = book.application.ActiveWorkbook
    sheets = wb.Worksheets
    book["A1:B1"] = [["Month", "Unit price"]]
    book["A2:A13"] = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split()
    book["B2:B13"] = rates
    book["C1:D1"] = [["Units", 10]]
    wb.Names.call("Add", "units", "=Sheet1!$D$1")
    for month in months:
        sheets.call("Add", Missing, sheets.get("Item", sheets.Count)).Name = month
        book[month + "!A1"] = month
        book[month + "!B1"] = text
        book[month + "!C1"] = "=SHEET()"

    def preview(formula, argument):
        f = engine.formula(formula, units=10) if argument else engine.formula(formula)
        f["Sheet1!B2:B13"] = rates
        f["Sheet1!D1"] = 10
        for month in months:
            f[month + "!A1"] = month
        if not argument:
            f.name("units", "=Sheet1!$D$1")
        return f

    for argument, column in [(True, "D"), (False, "E")]:
        quote = preview(text, argument)
        position = preview("=SHEET()", argument)
        print(column, "sheets", preview("=SHEETS()", argument).value)
        for month in months:
            address = month + "!B1"
            quote.place(address)
            position.place(address)
            print(address, position.value, quote.problems, quote.reads, quote.value, book[address])
            book[month + "!" + column + "1"] = quote.value
    book["C3:F3"] = [["Quarter", "Sheet", "Argument", "Definition"]]
    book["C4"] = "Total"
    for target, source in zip("DEF", "BDE"):
        book[target + "4"] = "=SUM(Jan:Mar!" + source + "1)"
    book.save("months.xlsx")
with Engine() as check:
    saved = check.open_workbook("months.xlsx")
    saved.calculate(True)
    print(saved["C3:F4"])
