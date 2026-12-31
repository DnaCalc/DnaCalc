"""Allocate one freight charge to three shipments by weight."""
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:C5"] = [["Shipment", "Weight", "Share"],
                     ["Red", 3, None], ["Blue", 2, None], ["Gold", 1, None],
                     ["Freight", 180, None]]
    book["C5"] = "=SUM(C2:C4)"
    book.application.get("Range","A1:C5").ColumnWidth = 16
    book.calculate(True)
    book.save("freight.xlsx")
