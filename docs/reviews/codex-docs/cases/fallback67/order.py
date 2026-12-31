"""Compare a single fallback price in a cell with the same price supplied as a value."""
from dnacalc import Engine, ExcelError

codes = ["Milk", "Bread"]
prices = [100, 75]
items = ["Milk", "Bread", "Tea"]
units = [2, 1, 10]
lookup = "XLOOKUP(C2:C4,A2:A3,B2:B3,E2)"
formula = "=SUMPRODUCT(D2:D4," + lookup + ")"
with Engine() as e:
    b = e.new_workbook()
    b["A1:E1"] = [["Product", "Price", "Order", "Units", "Default"]]
    b["A2:A3"] = codes
    b["B2:B3"] = prices
    b["C2:C4"] = items
    b["D2:D4"] = units
    b["E2"] = 25
    b["A6:A10"] = ["Invoice", "Value", "Per item", "Check", "Unit sum"]
    b["B6"] = formula
    b["B7"] = formula.replace("E2", "E2+0")
    b["B8"] = "=SUM(E6:E8)"
    b["B9"] = "=2*B2+B3+10*E2"
    b["B10"] = "=SUM(" + lookup + ")"
    b["C5:E5"] = [["Product", "Price", "Charge"]]
    for r in range(2, 5):
        line = str(r+4)
        b["C"+line] = f"=C{r}"
        b["D"+line] = f"=XLOOKUP(C{r},A2:A3,B2:B3,E2)"
        b["E"+line] = f"=D{r}*D{line}"
    app = b.application
    app.get("Range","A1:E10").ColumnWidth = 14
    for address in ("A1:E1","C5:E5","A6:B6"):
        app.get("Range",address).Font.Bold = True
    for name, value in [("order", 25), ("higher", 50), ("pending", "=NA()")]:
        b["E2"] = value
        b.calculate(True)
        found = e.XLOOKUP(items, codes, prices, b["E2"])
        print(name, found, e.SUMPRODUCT(units, found), b["B6:B10"])
        try:
            print("steps", b.steps("B6")[-1].value)
        except ExcelError as ex:
            print("steps refused", ex)
        b.save(name+".xlsx")
    for value in [25, 50]:
        f = e.formula(formula)
        for address, data in zip(["A2:A3","B2:B3","C2:C4","D2:D4","E2"],
                                 [codes,prices,items,units,value]):
            f[address] = data
        print("preview", value, f.problems, f.value)
