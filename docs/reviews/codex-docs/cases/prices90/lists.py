from zipfile import ZipFile, ZIP_DEFLATED
from dnacalc import Engine

with Engine() as e:
    book = e.new_workbook()
    book["K1:L4"] = [["Item", "Unit cost"], ["Tea", 1], ["Coffee", 2], ["Milk", 0.5]]
    book.application.get("Range","A1:J1").ColumnWidth = 10
    book.save("source.xlsx")

for name, selection in [("prices","A1:B4"), ("costs","K2"), ("start","A1"), ("empty","G6")]:
    with ZipFile("source.xlsx") as src, ZipFile(name+".xlsx","w",ZIP_DEFLATED) as dst:
        for n in src.namelist():
            data = src.read(n)
            if n == "xl/worksheets/sheet1.xml":
                view = (f'<sheetViews><sheetView workbookViewId="0"><selection '
                        f'activeCell="{selection.split(":")[0]}" sqref="{selection}"/>'
                        '</sheetView></sheetViews>')
                assert b'<sheetViews>' not in data
                data = data.replace(b'<sheetData>',view.encode()+b'<sheetData>')
                data = data.replace(b"</worksheet>", b'<pageSetup paperSize="9" orientation="landscape"/></worksheet>')
            if n == "xl/workbook.xml":
                data = data.replace(b'<sheets>',b'<bookViews><workbookView activeTab="0"/></bookViews><sheets>')
                data = data.replace(b'</sheets>',b'</sheets><definedNames><definedName name="_xlnm.Print_Area" localSheetId="0">Sheet1!$A$1:$J$20</definedName></definedNames>')
            dst.writestr(n,data)
