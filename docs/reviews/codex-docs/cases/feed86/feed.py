from dnacalc import Engine, ExcelError

sources = {
    "pending": '="MSFT|"&INDEX(STOCKHISTORY("MSFT",46000,46000,0,0,1),1,1)',
    "error": "=NA()",
    "blank": None,
    "known": '="MSFT|"&500',
}

for name, price in sources.items():
    with Engine() as engine:
        book = engine.new_workbook()
        app = book.application
        app.ActiveSheet.Name = "Statement"
        app.ActiveWorkbook.Worksheets.call("Add").Name = "Feed"
        book["Statement!A1:B4"] = [
            ["Position", "Balance"], ["Cash", 125], ["MSFT", 350], ["Fees", -15]]
        book["Statement!A6:A7"] = ["Amounts", "Total"]
        book["Statement!B6"] = "=COUNT(B2:B4)"
        book["Statement!B7"] = (
            '=IFERROR(IF(AND(A2="Cash",A3="MSFT",A4="Fees",B6=3),SUM(B2:B4),"HOLD"),"HOLD")')
        app.get("Range", "Statement!A1:B1").Font.Bold = True
        app.get("Range", "Statement!A7:B7").Font.Bold = True
        app.get("Range", "Statement!A1:B1").ColumnWidth = 15
        book["Feed!A1:A4"] = ["Daily feed", "Cash|375", None, "Fees|-25"]
        book["Feed!A3"] = price
        book.calculate(True)
        book.save(name + ".xlsx")

    for action in ["update", "clear", "paste"]:
        with Engine() as engine:
            book = engine.open_workbook(name + ".xlsx")
            book.calculate(True)
            cells = lambda address: book.application.get("Range", address)
            incoming = cells("Feed!A2:A4")
            print(name, action, book["Feed!A2:A4"], book["Statement!B7"])
            if action == "paste":
                incoming.call("Copy")
                try:
                    incoming_value = cells("Feed!B2")
                    incoming_value.call("PasteSpecial", -4163)
                    print("Values", book["Feed!B2:B4"])
                except ExcelError as exc:
                    print("Values refused", exc)
                continue
            if action == "clear":
                cells("Statement!A2:B4").call("ClearContents")
            print(incoming.call("TextToColumns", cells("Statement!A2"), 1, 1,
                                False, False, False, False, False, True, "|"))
            book.calculate(True)
            print(book["Statement!A2:B4"], book["Statement!B7"])
            book.save("py-" + action + "-" + name + ".xlsx")
