"""Compare the whole hours received from two sessions of equal duration."""
from dnacalc import Engine

with Engine() as engine:
    received = set()

    @engine.function
    def TIME_FEE(hours: int):
        received.add(hours)
        return 150 * hours

    book = engine.new_workbook()
    book["A1:H1"] = [["From", "To", "Hours", "Is 2.5", "Fee", "Sheet", "Whole", "Exact half"]]
    for row, start in [(2,8), (3,12)]:
        book[f"A{row}"] = f"=TIME({start},0,0)"
        book[f"B{row}"] = f"=TIME({start+2},30,0)"
        for col, expr in zip("CDEFGH", [
            "24*(B@-A@)", "C@=2.5", "TIME_FEE(C@)", "150*ROUND(C@,0)",
            "TIME_FEE(ROUND(C@,0))", "TIME_FEE(ROUND(C@,6))"
        ]):
            book[col + str(row)] = "=" + expr.replace("@", str(row))
    book["A4"] = "Total"
    for col in "EFGH":
        book[col+"4"] = f"=SUM({col}2:{col}3)"
    book["A6:B6"] = [["Hours", "Fee"]]
    book["A7:A10"] = [1.5, 2.5, 2.6, 3.5]
    for n in range(7,11):
        book[f"B{n}"] = f"=TIME_FEE(A{n})"
    app = book.application
    app.get("Range", "A1:H10").ColumnWidth = 13
    app.get("Range", "A2:B3").NumberFormat = "hh:mm"
    app.get("Range", "C2:C3").NumberFormat = "0.00"
    book.calculate(True)
    for row in (2,3):
        print([app.get("Range", key+str(row)).Text for key in "ABCDEFGH"])
    print(book["C2:H3"], book["E4:H4"], book["A7:B10"], sorted(received))
    book.save("hours.xlsx")
    again = engine.open_workbook("hours.xlsx")
    again.calculate(True)
    print("Reopened", again["C2:H3"], again["E4:H4"])
