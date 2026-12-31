from datetime import datetime, timedelta
from dnacalc import Engine

with Engine() as engine:
    booked = datetime.now().replace(second=0, microsecond=0)
    book = engine.new_workbook()
    book["A1:B8"] = [
        ["Offer", "Quote"], ["Units", 6],
        ["Offer ends", booked - timedelta(hours=1)],
        ["Priced at", None], ["Unit price", None], ["Due", None],
        ["Status", None], ["Ordered at", booked]
    ]
    book["B4"] = "=NOW()"
    book["B5"] = "=IF(B4<B3,50,75)"
    book["B6"] = "=B2*B5"
    book["B7"] = '=IF(B4<B3,"Discount","Regular")'
    app = book.application
    app.get("Range", "A1:B8").ColumnWidth = 22
    for cell in ["B3:B4", "B8"]:
        app.get("Range", cell).NumberFormat = "dd mmm yyyy hh:mm"
    print(booked, book["B4:B7"])
    book.save("book.xlsx")
    book["B4"] = "=B8"
    print("Fixed", book["B4:B7"])
    book.save("fixed.xlsx")
