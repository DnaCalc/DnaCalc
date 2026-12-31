from dnacalc import Engine, Missing

rates = [["Year", 2025, 2026], ["Limit", 370500, 450000], ["Rate", 0.31, 0.20]]
named = "=IF(B1>Limit, (B1-Limit)*Rate, 0)"
direct = "=IF(B1>Rates!C$2, (B1-Rates!C$2)*Rates!C$3, 0)"

with Engine() as excel:
    def quote(col, where=None):
        tax = excel.formula(named if col else direct)
        if where:
            tax.place(where)
        tax["B1"] = 520000
        tax["Rates!A1:C3"] = rates
        if col:
            tax.name("Limit", "=Rates!" + col + "$2")
            tax.name("Rate", "=Rates!" + col + "$3")
        print(col or "Direct", where, tax.value, tax.reads, tax.problems)
        return tax.value

    quotes = [quote(None), quote("C"), quote("C","A1"), quote("$C")]
    book = excel.new_workbook()
    app = book.application
    first = app.ActiveSheet
    sheet = app.ActiveWorkbook.Worksheets.call("Add", Missing, first)
    sheet.Name = "Rates"
    first.call("Activate")
    first.get("Range","A1:B6").ColumnWidth = 18
    sheet.get("Range","A1:C3").ColumnWidth = 15
    book["Rates!A1:C3"] = rates
    book["Sheet1!A1:B5"] = [["Income", 520000], ["Direct", quotes[0]],
                            ["Named", quotes[1]], ["Named at A1", quotes[2]],
                            ["Fixed", quotes[3]]]
    book["Sheet1!A6"] = "Sheet total"
    book["Sheet1!B6"] = direct
    print(book["Sheet1!B1:B6"])
    book.save("tax.xlsx")
