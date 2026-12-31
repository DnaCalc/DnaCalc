"""Prepare four prints of the same transactions and compare two filters on each."""
from dnacalc import Engine

for style in ("mix", "font", "format", "rule"):
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:C6"] = [
            ["Amount", "Ref", "Action"],
            [-150, "N21", "Return"],
            [200, "S03", "Bill"],
            [-65, "E17", "Return"],
            [300, "W43", "Bill"],
            [75, "S04", "Bill"],
        ]
        book["B7:B8"] = ["On report", "Returns"]
        book["A7"] = "=SUBTOTAL(109,A2:A6)"
        book["A8"] = '=SUMIF(A2:A6,"<0")'
        sheet = book.application.ActiveSheet
        sheet.get("Range", "A1:C8").ColumnWidth = 16
        amounts = sheet.get("Range", "A2:A6")
        normal = "#,##0.00;(#,##0.00)"
        negative = "#,##0.00;[Red](#,##0.00)"
        amounts.NumberFormat = negative if style == "format" else normal
        if style in ("font", "mix"):
            sheet.get("Range", "A2").Font.Color = 255
            if style == "font":
                sheet.get("Range", "A4").Font.Color = 255
            else:
                sheet.get("Range", "A4").NumberFormat = negative
        if style == "rule":
            amounts.FormatConditions.call("Add", 1, 6, "0").Font.Color = 255
        sheet.get("Range", "A1:C6").call("AutoFilter")
        book.calculate(True)
        book.save(style + ".xlsx")

    for mode in ("red", "negative"):
        with Engine() as engine:
            book = engine.open_workbook(style + ".xlsx")
            book.calculate(True)
            sheet = book.application.ActiveSheet
            data = sheet.get("Range", "A1:C6")
            colors = [sheet.get("Range", cell).DisplayFormat.Font.Color for cell in ("A2", "A4")]
            if mode == "red":
                data.call("AutoFilter", 1, 255, 9)
            else:
                data.call("AutoFilter", 1, "<0")
            book.calculate(True)
            print(style, colors, mode, book["A7"], book["A8"])
            book.save(style + "-" + mode + ".xlsx")
