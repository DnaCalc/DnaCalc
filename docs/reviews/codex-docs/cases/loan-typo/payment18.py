import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:B3"] = [["Amount", 250_000], ["Months", 240], ["Rate", 0.0925]]
    book["A4"] = "Payment"
    book["B4"] = "=PMT(B3/12, B2, -B1)"
    book["A5"] = "Annual cost"
    book["B5"] = "=B4*12"
    excel = book.application
    excel.get("Range", "A1:B5").ColumnWidth = 18
    excel.get("Range", "B3").NumberFormat = "0.00%"
    excel.get("Range", "B4:B5").NumberFormat = "#,##0.00"
    excel.get("Range", "B1:B3").Locked = False
    excel.ActiveSheet.call("Protect")
    book.save("loan.xlsx")

def show(book):
    a = book.application
    print(a.ActiveSheet.ProtectContents, a.get("Range", "B1").Locked,
          a.get("Range", "B4").Locked, book["B1:B5"])

for method in ("set", "enter", "amount"):
    with dnacalc.Engine() as engine:
        book = engine.open_workbook("loan.xlsx")
        print(method)
        show(book)
        try:
            if method == "set":
                book["B4"] = 275000
            else:
                book.enter("B1" if method == "amount" else "B4", "275000")
        except dnacalc.ExcelError as error:
            print(error)
        book.save("py-" + method + ".xlsx")
    with dnacalc.Engine() as engine:
        saved = engine.open_workbook("py-" + method + ".xlsx")
        saved.calculate(True)
        show(saved)
