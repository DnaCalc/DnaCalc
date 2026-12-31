from dnacalc import Engine, Missing

for suffix, west, east, rule in [('Budget', 7, 7, True), ('Fixed', 7, 7, False),
                                  ('Different', 7, 8, True), ('Plain', 7, 8, False)]:
    with Engine() as engine:
        book = engine.new_workbook()
        cells = lambda address: book.application.get("Range", address)
        book["A1:D5"] = [["Till", "Net", "With tax", "Region"],
                         [west, 1000, None, "West"], [west, 200, None, "West"],
                         [east, 800, None, "East"], [east, -300, None, "East"]]
        for i in range(2,6):
            book[f"C{i}"] = f"=B{i}*1.15"
        cells("A1:D1").ColumnWidth = 18
        cells("A1:D1").Font.Bold = True
        cells("A2:A5").NumberFormat = '"East "00'
        if rule:
            fmt = cells("A2:A5").FormatConditions.call("Add", 2, Missing, '=$D2="West"')
            fmt.NumberFormat = '"West "00'
        else:
            cells("A2:A3").NumberFormat = '"West "00'
        book.calculate(True)
        book.save(suffix + ".xlsx")
