"""Create three cash requests and mark any excess with HOLD."""
from dnacalc import Engine, Missing

for kind, price in [
    ("shares", 'INDEX(STOCKHISTORY("MSFT",46000),2,2)'),
    ("prefix", 'INDEX(_xlfn.STOCKHISTORY("MSFT",46000),2,2)'),
    ("error", "1/0"),
    ("fixed", "400"),
]:
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:E4"] = [
            ["Batch", "Kind", "Cash limit", "Instruction", "Requested"],
            ["Gold", "Cash", 300, None, 350],
            ["Blue", "Cash", 250, None, 250],
            ["Green", "Cash", 100, None, 75],
        ]
        for i in range(2, 5):
            book[f"D{i}"] = f"=E{i}"
        app = book.application
        app.get("Range", "A1:E4").ColumnWidth = 16
        app.get("Range", "A1:E1").Font.Bold = True
        payments = app.get("Range", "D2:D4")
        payments.NumberFormat = '"PAY "0'
        test = f'=D2>IF(B2="Cash",C2,{price})'
        warning = payments.FormatConditions.call("Add", 2, Missing, test)
        warning.Interior.Color = 255
        warning.NumberFormat = '"HOLD"'
        book.calculate(True)
        red = app.get("Range", "D2").DisplayFormat.Interior.Color == 255
        print(kind, warning.Formula1, "red" if red else "plain")
        book.save(kind + ".xlsx")
        book["F1"] = "Over limit"
        book["F2"] = warning.Formula1
        print("F2", book["F2"], book.why("F2"))
        book.save("check-" + kind + ".xlsx")
