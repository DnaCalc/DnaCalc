"""Compare all 27 baskets at three prices for items missing from the price list."""
from itertools import product
from dnacalc import Engine

with Engine() as e:
    b = e.open_workbook("order.xlsx")
    b["B9"] = "=SUMPRODUCT(D2:D4,XLOOKUP(C2:C4,A2:A3,B2:B3,25))"
    checked = 0
    for price in (25,50,100):
        b["E2"] = price
        kept = lost = 0
        for basket in product(["Milk","Bread","Tea"], repeat=3):
            b["C2:C4"] = list(basket)
            b.calculate(True)
            def charge(default):
                rates = dict(Milk=100, Bread=75, Tea=default)
                return sum(q*rates[item] for q,item in zip([2,1,10],basket))
            direct = e.SUMPRODUCT([2,1,10], e.XLOOKUP(list(basket),["Milk","Bread"],[100,75],price))
            assert b["B7"] == b["B8"] == direct == charge(price)
            assert b["B9"] == charge(25)
            assert b["B6"] == charge(0)
            if b["B6"] == charge(price):
                kept += 1
            else:
                lost += 1
            checked += 1
        print(price, "agreed", kept, "undercharged", lost)
    print("checked", checked)
