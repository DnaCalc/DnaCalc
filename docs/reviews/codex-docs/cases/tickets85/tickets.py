"""Make two identically printed lists and compare the keys for removing duplicate rows."""
from dnacalc import Engine, Missing

for name in ("rule", "direct", "text"):
    with Engine() as engine:
        book = engine.new_workbook()
        area = lambda key: book.application.get("Range", key)
        book["A1:C5"] = [["Ticket", "Depot", "Units"], [101, "North", 10],
                         [101, "South", 30], [101, "North", 10], [102, "North", 20]]
        book["D1"] = "Due"
        area("A1:D7").ColumnWidth = 16
        area("A1:D7").RowHeight = 21
        for row in range(2, 6):
            book[f"D{row}"] = f"=C{row}*75"
            depot = book[f"B{row}"]
            if name == "direct":
                area(f"A{row}").NumberFormat = f'"{depot}-"000'
            if name == "text":
                book[f"A{row}"] = f'{depot}-{int(book[f"A{row}"])}'
        if name == "rule":
            area("A2:A5").NumberFormat = '"North-"000'
            south = area("A2:A5").FormatConditions.call("Add", 2, Missing, '=$B2="South"')
            south.NumberFormat = '"South-"000'
        book["A7"] = "Total"
        book["D7"] = "=SUBTOTAL(109,D2:D5)"
        book.calculate(True)
        book.save(name + ".xlsx")
    for tag, columns in [("ticket", [1]), ("depot", [1, 2]), ("all", [1, 2, 3, 4])]:
        with Engine() as engine:
            book = engine.open_workbook(name + ".xlsx")
            book.calculate(True)
            area = lambda key: book.application.get("Range", key)
            print(name, tag, area("A3").Text, area("A3").DisplayFormat.NumberFormat)
            area("A1:D5").call("RemoveDuplicates", columns, 1)
            book.calculate(True)
            print(book["A2:D5"], book["D7"])
            book.save("py-" + name + "-" + tag + ".xlsx")
