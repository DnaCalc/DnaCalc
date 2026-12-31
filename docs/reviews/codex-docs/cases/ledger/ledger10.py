"""Two opposite entries. Only their number format supplies a colour for losses."""
import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:D3"] = [["Month", "Net", "Cells", "Text"],
                     ["Jan", -400, None, None], ["Feb", 400, None, None]]
    book.application.get("Range", "B2:B3").NumberFormat = "0.00;[Red]0.00"
    book["A4"] = "Total"
    for col in "BCD":
        book[col+"4"] = f"=SUM({col}2:{col}3)"
    book.save("ledger.xlsx")
