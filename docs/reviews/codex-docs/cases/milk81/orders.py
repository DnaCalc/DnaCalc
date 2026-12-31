from dnacalc import Engine, Missing

with Engine() as e:
    b = e.new_workbook()
    b["A1:C4"] = [["Item", "Qty", "Bill"], ["Bread", 3, None],
                  ["Milk", 5, None], ["Tea", 2, None]]
    b["E1:F4"] = [["Item", "Price"], ["Milk", 150], ["Tea", 65], ["Bread", 85]]
    a = b.application
    a.get("Range", "A1:F8").ColumnWidth = 13
    a.get("Range", "D1").ColumnWidth = 3
    t = a.ActiveSheet.ListObjects.call("Add", 1, a.get("Range", "A1:C4"), Missing, 1)
    t.Name = "Orders"
    a.get("Range", "C2").Formula = "=[@Qty]*FILTER($F$2:$F$4,$E$2:$E$4=[@Item])"
    b["E7:E8"] = ["Invoice", "Lines"]
    b["F7"] = "=SUM(Orders[Bill])"
    b["F8"] = "=ROWS(Orders)"
    b.calculate(True)
    print(b["C2:C4"], b["F7:F8"])
    b.save("orders.xlsx")
    a.get("Range", "C2").Formula = "=[@Qty]*XLOOKUP([@Item],$E$2:$E$4,$F$2:$F$4)"
    b.calculate(True)
    b.save("lookup.xlsx")
