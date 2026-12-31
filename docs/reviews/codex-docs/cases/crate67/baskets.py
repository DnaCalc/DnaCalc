"""Check every nonempty selection of six products, with and without the deposit column."""
from dnacalc import Engine

items = ["Milk", "Bread", "Water", "Juice", "Tea", "Coffee"]
prices = [100, 75, 30, 45, 50, 85]
deposits = [150, 0, 35, 15, 5, 45]
amounts = [[p, d] for p, d in zip(prices, deposits)]
with Engine() as e:
    b = e.new_workbook()
    b["A2:A7"] = items
    b["B2:C7"] = amounts
    b["F2"] = "=FILTER(A2:A7,D2:D7)"
    b["H2"] = "=XLOOKUP(F2#,A2:A7,B2:C7)"
    b["B9"] = "=SUM(H2#)"
    b["B10"] = "=SUM(XLOOKUP(F2#,A2:A7,B2:B7))+SUM(XLOOKUP(F2#,A2:A7,C2:C7))"
    bad, good = 0, 0
    for mask in range(1,64):
        selected = [bool(mask & (1 << k)) for k in range(6)]
        bill = sum(sum(row) for row,flag in zip(amounts,selected) if flag)
        base = sum(p for p,flag in zip(prices,selected) if flag)
        b["D2:D7"] = selected
        b.calculate(True)
        order = e.FILTER(items, selected)
        combined = e.SUM(e.XLOOKUP(order,items,amounts))
        separate = e.SUM(e.XLOOKUP(order,items,prices))+e.SUM(e.XLOOKUP(order,items,deposits))
        assert b["B10"] == separate == bill
        assert b["B9"] == combined == (base if sum(selected)>1 else bill)
        if combined != bill:
            bad += 1
        else:
            good += 1
    print("Combined agreed", good, "missed a deposit", bad, "separate agreed", good+bad)
