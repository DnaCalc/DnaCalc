"""Check the published loan example's two printed payments, with a zero-rate control."""
from decimal import Decimal as D, ROUND_HALF_UP
from dnacalc import Engine


def cents(v):
    return v.quantize(D(".01"), rounding=ROUND_HALF_UP)


with Engine() as engine:
    b = engine.new_workbook()
    b["A1:D1"] = [["Loan check", "Score 640", "Score 712", "Control"]]
    b["A2:A13"] = ["Principal", "Months", "Annual rate", "PMT before display",
                   "Quoted per month", "Total using PMT", "Total at quote",
                   "Balance using PMT", "Balance at quote", "Last to settle",
                   "Interest using PMT", "Interest at settlement"]
    cells = lambda address: b.application.get("Range", address)
    cells("A1:A13").ColumnWidth = 26
    cells("B1:D13").ColumnWidth = 19
    cells("A1:D1").Font.Bold = True
    cells("B4:D4").NumberFormat = "0.00%"
    cells("B5:D5").NumberFormat = "0.000000000"
    cells("B6:D13").NumberFormat = "#,##0.00"
    for col, principal, rate, quoted in [("B", 250000, "0.115", "2666.07"),
                                         ("C", 250000, "0.0925", "2289.67"),
                                         ("D", 240000, "0", "1000.00")]:
        b[col+"2:"+col+"4"] = [principal, 240, float(rate)]
        b[col+"6"] = float(quoted)
        for row, formula in [
            (5, "=PMT(B4/12,B3,-B2)"),
            (7, "=B5*B3"),
            (8, "=B6*B3"),
            (9, "=ROUND(FV(B4/12,B3,B5,-B2),2)"),
            (10, "=ROUND(FV(B4/12,B3,B6,-B2),2)"),
            (11, "=ROUND(B6+B10,2)"),
            (12, "=B5*B3-B2"),
            (13, "=ROUND((B3-1)*B6+B11-B2,2)"),
        ]:
            b[col+str(row)] = formula.replace("B", col)

        balance = D(principal)
        for month in range(240):
            balance += balance * D(rate) / 12
            balance -= D(quoted)
        assert b[col+"9"] == 0
        assert b[col+"10"] == float(cents(balance))
        assert b[col+"11"] == float(cents(balance + D(quoted)))
        print(col, b[col+"5"], b[col+"7"], b[col+"8"], cents(balance), b[col+"11"])
    b.save("payments.xlsx")
