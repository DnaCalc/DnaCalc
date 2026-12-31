from dnacalc import Engine
from dnacalc.functions import XLOOKUP, ISBLANK, IF

print("Guide", XLOOKUP("milk", ["bread", "milk"], [18.5, 21.99]))
items = ["bread", "milk", "tea"]
prices = [18.5, None, 0]
with Engine() as e:
    b = e.new_workbook()
    b["A1:H1"] = [["Item", "Price", "Order", "Units", "Direct", "Formula", "Sheet", "Check first"]]
    b["A2:A4"] = items
    b["B2:B4"] = prices
    for row, item in enumerate(items + ["coffee"], 2):
        b[f"C{row}"] = item
        b[f"D{row}"] = 6
        price = XLOOKUP(item, items, prices, 25)
        b[f"E{row}"] = 6 * IF(ISBLANK(price), 25, price)
        find = f"XLOOKUP(C{row},A2:A4,B2:B4,25)"
        expr = f"=D{row}*IF(ISBLANK({find}),25,{find})"
        f = e.formula(expr)
        f["A2:A4"] = items
        f["B2:B4"] = prices
        f[f"C{row}"] = item
        f[f"D{row}"] = 6
        b[f"F{row}"] = f.value
        b[f"G{row}"] = expr
        missing = XLOOKUP(item, items, ISBLANK(prices), False)
        b[f"H{row}"] = 6 * IF(missing, 25, price)
        print(item, price, ISBLANK(price), b[f"E{row}:H{row}"])
    for col in "EFGH":
        b[col + "6"] = f"=SUM({col}2:{col}5)"
    b.application.get("Range", "A1:H6").ColumnWidth = 13
    b.save("py-order.xlsx")
    print("Saved", e.open_workbook("py-order.xlsx")["E6:H6"])
