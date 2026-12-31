from dnacalc import Engine

def add_chart(book, last):
    sheet = book.application.ActiveSheet
    chart = sheet.call("ChartObjects").call("Add", 10, 136, 380, 202).Chart
    chart.call("SetSourceData", sheet.get("Range", "A1:B" + str(last)), 2)
    chart.ChartType = 51
    chart.HasLegend = False
    chart.HasTitle = True
    chart.ChartTitle.Text = "Dispatch"
    series = chart.call("SeriesCollection", 1)
    series.HasDataLabels = True
    for row in range(2, last + 1):
        label = series.call("Points", row - 1).DataLabel
        label.Formula = "=Sheet1!$D$" + str(row)

def build(file, orders):
    with Engine() as engine:
        book = engine.new_workbook()
        last = len(orders) + 1
        book["A1:D1"] = [["Order", "Units", "Stock", "Dispatch"]]
        book["A2:C" + str(last)] = orders
        for n in range(2, last + 1):
            book[f"D{n}"] = f'=IF(B{n}<=C{n},"SHIP","WAIT")'
        book["A6"] = "Can ship"
        book["B6"] = f'=SUMIF(D2:D{last},"SHIP",B2:B{last})'
        app = book.application
        app.get("Range", "A1:D6").ColumnWidth = 15
        app.get("Range", "A1:D1").Font.Bold = True
        app.get("Range", "D1:D6").HorizontalAlignment = -4108
        book.calculate(True)
        add_chart(book, last)
        book.save(file)

if __name__ == "__main__":
    orders = [["Red", 8, 8], ["Blue", 12, 20], ["Gold", 30, 6]]
    build("queue.xlsx", orders)
    build("remaining.xlsx", orders[1:])
    for op in ("Delete", "Insert", "Hide"):
        with Engine() as engine:
            book = engine.open_workbook("queue.xlsx")
            app = book.application
            row = app.get("Range", "A3" if op == "Insert" else "A2").EntireRow
            if op == "Hide":
                row.Hidden = True
            else:
                row.call(op)
            if op == "Insert":
                book["A3:C3"] = [["Rush", 25, 5]]
                book["D3"] = '=IF(B3<=C3,"SHIP","WAIT")'
            book.calculate(True)
            book.save("py-" + op + ".xlsx")
