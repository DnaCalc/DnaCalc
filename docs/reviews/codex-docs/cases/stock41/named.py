"""A visible change to a named maximum, using the same stock as stock.py."""
from dnacalc import Engine

for row in [2, 3]:
    with Engine() as engine:
        book = engine.open_workbook("old.xlsx")
        app = book.application
        app.ActiveWorkbook.Names.call("Add", "RedLimit", f"=Sheet1!$C${row}")
        rule = app.get("Range", "B2").Validation
        rule.call("Delete")
        rule.call("Add", 1, 1, 8, "=RedLimit")
        book.calculate(True)
        book.save(f"limit{row}.xlsx")
