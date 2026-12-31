from zipfile import ZipFile
import dnacalc

with dnacalc.Engine(seed=7) as engine:
    book = engine.new_workbook()
    book["A1"] = 200
    book["A2"] = "=RAND()"
    book["A3"] = "=A1*A2"
    book["B1"] = 24
    book.save("random.xlsx")

for x in (0, 1):
    with ZipFile("random.xlsx") as src, ZipFile(f"draw{x}.xlsx", "w") as dst:
        for item in src.infolist():
            data = src.read(item)
            if item.filename == "xl/workbook.xml":
                assert data.count(b"<calcPr ") == 1
                data = data.replace(b"<calcPr ", f'<calcPr calcMode="manual" calcOnSave="{x}" calcCompleted="1" '.encode())
            dst.writestr(item, data)
