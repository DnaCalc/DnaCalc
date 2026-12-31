"""Hold quotes marked in red. Compare against the worksheet and filter."""
from dnacalc import Engine, Missing, ExcelError

def register(engine):
    calls = []

    @engine.function
    def RATE_FOR(score: float):
        calls.append(score)
        return 0.0925 if score >= 700 else 0.115

    return calls

def make(book, rule):
    book["A1:F4"] = [
        ["Score", "Quote", "Max rate", "Quoted PMT", "Max PMT", "Above max"],
        [640, 0.12, None, None, None, None],
        [700, 0.0925, None, None, None, None],
        [712, 0.115, None, None, None, None],
    ]
    for row in range(2, 5):
        book[f"C{row}"] = f"=RATE_FOR(A{row})"
        book[f"D{row}"] = f"=PMT(B{row}/12,240,-250000)"
        book[f"E{row}"] = f"=PMT(C{row}/12,240,-250000)"
        book[f"F{row}"] = f"=B{row}>C{row}"
    book["A6:A7"] = ["On report", "Above max"]
    book["B6"] = "=SUBTOTAL(102,A2:A4)"
    book["B7"] = "=COUNTIF(F2:F4,TRUE)"
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:F7").ColumnWidth = 14
    sheet.get("Range", "B2:C4").NumberFormat = "0.00%"
    sheet.get("Range", "D2:E4").NumberFormat = "#,##0.00"
    quotes = sheet.get("Range", "B2:B4")
    flag = quotes.FormatConditions.call("Add", 2, Missing, "=B2>" + rule)
    flag.Interior.Color = 255
    flag.NumberFormat = '"HOLD"'
    sheet.get("Range", "A1:F4").call("AutoFilter")

def check(book, calls, name):
    book.calculate(True)
    sheet = book.application.ActiveSheet
    print(name, book["A2:F4"], "scores", calls)
    calls.clear()
    red = [i for i in range(2, 5) if sheet.get("Range", f"B{i}").DisplayFormat.Interior.Color == 255]
    print("red rows", red, "scores", calls)
    book["G1:G4"] = ["Decision"] + ["HOLD" if i in red else "SEND" for i in range(2, 5)]
    book.save(name + ".xlsx")
    try:
        sheet.get("Range", "A1:F4").call("AutoFilter", 2, 255, 8)
    except ExcelError as why:
        print(why)
    print("on report", book["B6"], "above max", book["B7"], "scores", calls)

if __name__ == "__main__":
    for name, rate in [("direct", "RATE_FOR(A2)"),
                       ("fallback", "IFERROR(RATE_FOR(A2),0.115)"),
                       ("cell", "C2"),
                       ("plain", "IF(A2>=700,0.0925,0.115)")]:
        with Engine() as engine:
            calls = register(engine)
            book = engine.new_workbook()
            make(book, rate)
            book.calculate(True)
            book.save(name + ".xlsx")
            check(book, calls, "new-" + name)
        with Engine() as engine:
            calls = register(engine)
            book = engine.open_workbook(name + ".xlsx")
            check(book, calls, "py-" + name)
