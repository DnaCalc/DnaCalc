"""Compare the terminal filter with a numeric criterion on the same files."""
from dnacalc import Engine
import json
import subprocess

for source in ("sales-first", "sales-last", "sales-none"):
    path = source + "-numeric.xlsx"
    with Engine(locale="en-US") as engine:
        book = engine.open_workbook(source + ".xlsx")
        book.application.get("Range", "A1:B5").call("AutoFilter", 1, 0.15)
        book.calculate(True)
        book.save(path)
    with Engine(locale="en-US") as check:
        saved = check.open_workbook(path)
        assert saved["B6:B8"] == [[215], [215], [2]]
        print(source, saved["B6:B8"])
    subprocess.check_output(["dnacalc","print",path,"--out",path+".pdf"])
    assert json.loads(subprocess.check_output(["dnacalc","diff",path,"--json"]))["matched"] == 3
