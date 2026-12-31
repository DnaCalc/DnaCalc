from decimal import Decimal, ROUND_HALF_UP
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:D1"] = [["Price", "Quote", "Due", "Short"]]
    for row, price in enumerate(range(1000,2000),2):
        amount = price + .50
        book[f"A{row}:B{row}"] = [[amount,round(engine.PMT(0,4,-amount),2)]]
        book[f"C{row}"] = f"=ROUND(PMT(0,4,-A{row}),2)"
        book[f"D{row}"] = f"=IF(B{row}<C{row},1,0)"
    book["D1002"] = "=SUM(D2:D1001)"
    for price,quote,due,short in book["A2:D1001"]:
        assert due == float((Decimal(price)/4).quantize(Decimal(".01"), rounding=ROUND_HALF_UP))
        assert short == (quote < due)
    print(book["D1002"])
    book.save("batch.xlsx")
