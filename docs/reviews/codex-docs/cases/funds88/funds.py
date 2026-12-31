from dnacalc import Engine

for case, price in [('pending','INDEX(STOCKHISTORY("MSFT",46000),2,2)'),
                    ('low','250'), ('high','500'), ('blank',None), ('error','NA()')]:
    with Engine() as engine:
        book = engine.new_workbook()
        app = book.application
        app.ActiveSheet.Name = "Funds"
        book["A1:B3"] = [["Band","Balance"], [None,1200], ["Term",350]]
        book["A5:B7"] = [["Band","Balance"], [None,800], ["Term",150]]
        if price:
            book["A6"] = '=IF(' + price + '>300,"Growth","Income")'
        app.get("Range","A1:B1").ColumnWidth = 16
        app.ActiveWorkbook.Worksheets.call("Add").Name = "Payment"
        book["Payment!A1"] = "Band"
        book["Payment!A6:A10"] = ["All funds","Blank = cash","Transfer","Decision","Input total"]
        for row, formula in [(6,"=SUM(B2:B5)"), (7,'=SUMIF(A2:A5,"",B2:B5)'),
                             (8,1500), (9,'=IF(B7>=B8,"PAY","HOLD")'),
                             (10,"=SUM(Funds!B2:B3,Funds!B6:B7)")]:
            book[f"Payment!B{row}"] = formula
        app.get("Range","Payment!A1:B1").ColumnWidth = 18
        app.get("Range","Payment!A1:B1").Font.Bold = True
        app.get("Range","Payment!A9:B9").Font.Bold = True
        book.calculate(True)
        print(case, book["Funds!A6"], book.why("Funds!A6"))
        book.save(case + ".xlsx")
