"""Two ordinary XLSX files differing only in the linked title's string cache."""

from pathlib import Path
import sys
from zipfile import ZipFile

import xlsxwriter


folder = Path(sys.argv[1])
folder.mkdir(parents=True, exist_ok=True)
for file in ["cached.xlsx", "empty.xlsx"]:
    with xlsxwriter.Workbook(folder / file, {"constant_memory": True, "tmpdir": str(folder)}) as book:
        sheet = book.add_worksheet("Data")
        sheet.write_row("A1", ["Region", "Amount", "Sales"])
        sheet.write_row("A2", ["East", 12])
        sheet.write_row("A3", ["West", 37])
        chart = book.add_chart({"type": "column"})
        chart.add_series({
            "name": "=Data!$B$1", "name_data": ["Amount"],
            "categories": "=Data!$A$2:$A$3", "categories_data": ["East", "West"],
            "values": "=Data!$B$2:$B$3", "values_data": [12, 37],
        })
        title = {"name": "=Data!$C$1"}
        if file == "cached.xlsx":
            title["data"] = ["Sales"]
        chart.set_title(title)
        sheet.insert_chart("D3", chart)

with ZipFile(folder / "cached.xlsx") as cached, ZipFile(folder / "empty.xlsx") as empty:
    part = "xl/charts/chart1.xml"
    assert {p for p in cached.namelist() if p.startswith("xl/") and cached.read(p) != empty.read(p)} == {part}
    full = b'<c:ptCount val="1"/><c:pt idx="0"><c:v>Sales</c:v></c:pt>'
    assert cached.read(part).replace(full, b'<c:ptCount val="0"/>') == empty.read(part)
