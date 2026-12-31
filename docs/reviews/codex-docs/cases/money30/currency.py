from dnacalc import Engine

def show(book):
    book.calculate(True)
    for row in (4, 5, 6):
        cell = book.application.get("Range", "B" + str(row))
        print(row, cell.NumberFormat, repr(cell.Text))

with Engine(locale="en-US") as engine:
    book = engine.new_workbook()
    book["A1:B3"] = [["Amount", 250000], ["Months", 240], ["Rate", 0.0925]]
    book["A4:A6"] = ["Payment", "Copy", "Quoted symbol"]
    book["B4"] = "=PMT(B3/12,B2,-B1)"
    book["B5"] = "=B4"
    book["B6"] = "=B4"
    excel = book.application
    excel.get("Range", "A1:B6").ColumnWidth = 24
    excel.get("Range", "B5").NumberFormat = "$#,##0.00"
    excel.get("Range", "B6").NumberFormat = '"$"#,##0.00'
    show(book)
    book.save("base.xlsx")

for locale in ["en-GB", "ja-JP", "en-ZA", "en-US"]:
    for case, rows in [("untouched", []), ("payment", [4]), ("copies", [5, 6])]:
        path = "py-" + locale + "-" + case + ".xlsx"
        print(path)
        with Engine(locale=locale) as engine:
            book = engine.open_workbook("base.xlsx")
            show(book)
            for row in rows:
                cell = book.application.get("Range", "B" + str(row))
                cell.NumberFormat = cell.NumberFormat
            show(book)
            book.save(path)
        with Engine(locale=locale) as check:
            show(check.open_workbook(path))
