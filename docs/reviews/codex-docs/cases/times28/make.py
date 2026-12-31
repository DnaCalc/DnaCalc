"""Create a timesheet and an earlier invoice with the released wheel."""
from dnacalc import Engine

with Engine() as engine:
    source = engine.new_workbook()
    source["A1:E4"] = [["Day", "Actual", "Zero", "Middle", "First"],
                        ["Mon", 2, 2, 2, None],
                        ["Tue", 1, 1, None, 2],
                        ["Wed", None, 0, 1, 1]]
    source["A5"] = "Total"
    for col in "BCDE":
        source[col + "5"] = f"=SUM({col}2:{col}4)"
    source.calculate(True)
    source.save("hours.xlsx")
    invoice = engine.new_workbook()
    invoice["A1:D4"] = [["Day", "Hours", "Charge", "Actual"],
                         ["Mon", 2, None, 2], ["Tue", 2, None, 1], ["Wed", 2, None, None]]
    for i in range(2, 5):
        invoice[f"C{i}"] = f"=B{i}*75"
    invoice["A5"] = "Total"
    for col in "BCD":
        invoice[col + "5"] = f"=SUM({col}2:{col}4)"
    invoice.application.get("Range", "A1:D5").ColumnWidth = 13
    invoice.calculate(True)
    invoice.save("invoice.xlsx")
