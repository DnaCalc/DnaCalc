"""Check the two charges for each ordered item separately and together."""
from dnacalc import Engine

items = ["Milk", "Bread"]
amounts = [[100, 150], [75, 0]]
with Engine() as e:
    book = e.new_workbook()
    book["A1:D3"] = [["Item", "Price", "Deposit", "Ordered"],
                     ["Milk", 100, 150, True], ["Bread", 75, 0, False]]
    book["F1"] = "Order"
    book["F2"] = "=FILTER(A2:A3,D2:D3)"
    book["H1:I1"] = [["Price", "Deposit"]]
    book["H2"] = "=XLOOKUP(F2#,A2:A3,B2:C3)"
    book["A5:A9"] = ["Bill", "One formula", "Separate", "Check", "Columns"]
    book["B5"] = "=SUM(H2#)"
    book["B6"] = "=SUM(XLOOKUP(FILTER(A2:A3,D2:D3),A2:A3,B2:C3))"
    book["B7"] = "=SUM(XLOOKUP(F2#,A2:A3,B2:B3))+SUM(XLOOKUP(F2#,A2:A3,C2:C3))"
    book["B8"] = "=SUMIF(D2:D3,TRUE,B2:B3)+SUMIF(D2:D3,TRUE,C2:C3)"
    book["B9"] = "=COLUMNS(H2#)"
    app = book.application
    app.get("Range", "A1:I1").ColumnWidth = 9
    app.get("Range", "A1").ColumnWidth = 14
    for col in ("E","G"):
        app.get("Range", col+"1").ColumnWidth = 2
    app.get("Range", "A1:I1").Font.Bold = True
    app.get("Range", "A5:B5").Font.Bold = True
    for name, second in [("milk", False), ("both", True), ("again", False)]:
        book["D3"] = second
        book.calculate(True)
        order = e.FILTER(items, [True, second])
        result = e.XLOOKUP(order, items, amounts)
        print(name, order, result, e.SUM(result), book["B5:B9"])
        print("each", sum(e.SUM(e.XLOOKUP(key, items, amounts))
                          for key, yes in zip(items, [True, second]) if yes))
        book.save(name+".xlsx")
for name in ("milk", "both", "again"):
    with Engine() as e:
        book = e.open_workbook(name+".xlsx")
        book.calculate(True)
        print(name, book["H2:I3"], book["B5:B9"])
