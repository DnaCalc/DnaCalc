import dnacalc
from zipfile import ZipFile
engine = dnacalc.Engine()
book = engine.new_workbook()
book["A1:A3"] = [100, 1000, 3000]
book["C1"] = "=SORT(A1:A3)"
print("sorted amounts", book["C1:C3"])
book.save("original.xlsx")
engine.close()

# Simulate an input-only writer. Keep the saved SORT results as they were.
for filename, cell, old, new in [("later.xlsx", "A2", 1000, 240), ("first.xlsx", "A1", 100, 90)]:
    before = f'r="{cell}"><v>{old}</v>'.encode()
    after = f'r="{cell}"><v>{new}</v>'.encode()
    with ZipFile("original.xlsx") as src, ZipFile(filename, "w") as dst:
        for member in src.infolist():
            data = src.read(member)
            if member.filename == "xl/worksheets/sheet1.xml":
                assert data.count(before) == 1
                data = data.replace(before, after)
            dst.writestr(member, data)
