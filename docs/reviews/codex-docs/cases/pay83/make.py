"""Make two instructions. Cross out the depot which must not be paid."""
from dnacalc import Engine
from zipfile import ZipFile, ZIP_DEFLATED

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:C4"] = [["Pay to", "Amount", "With tax"], ["First", 100, None],
                     ["Second", 200, None], ["Total", None, None]]
    book["C2"] = "=B2*1.15"
    book["C3"] = "=B3*1.15"
    book["B4"] = "=SUM(B2:B3)"
    book["C4"] = "=SUM(C2:C3)"
    area = book.application.get("Range", "A1:C4")
    area.ColumnWidth = 19
    area.RowHeight = 26
    area.Font.Size = 14
    book.save("plain.xlsx")

def label(cancelled):
    parts = []
    for text in ["North", " / ", "South"]:
        mark = "<strike/>" if text == cancelled else ""
        parts.append(f'<r><rPr>{mark}<sz val="14"/></rPr><t xml:space="preserve">{text}</t></r>')
    return "".join(parts).encode()

for filename, first, second in [("pay.xlsx", "North", "South"), ("swap.xlsx", "South", "North")]:
    with ZipFile("plain.xlsx") as source, ZipFile(filename, "w", ZIP_DEFLATED) as out:
        for part in source.namelist():
            data = source.read(part)
            if part == "xl/sharedStrings.xml":
                data = data.replace(b"<t>First</t>", label(first)).replace(b"<t>Second</t>", label(second))
                assert data.count(b"<strike/>") == 2
            out.writestr(part, data)
