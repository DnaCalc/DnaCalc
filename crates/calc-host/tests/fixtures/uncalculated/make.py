"""Makes the workbooks of tests/uncalculated.rs: formulas a script wrote and no program calculated.

openpyxl 3.1.5 writes no saved values, XlsxWriter 3.3.7 writes 0 for each; both set fullCalcOnLoad."""
import datetime, pathlib
import openpyxl, xlsxwriter
from openpyxl.worksheet.formula import ArrayFormula

here = pathlib.Path(__file__).parent
date = datetime.datetime(2026, 12, 24)

book = openpyxl.Workbook()
book.properties.created = book.properties.modified = date
sheet = book.active
for row in ([2, "=A1*3"], [3, "=SUM(A1:A2)"], [4, '="total "&B2']):
    sheet.append(row)
sheet["C1"] = ArrayFormula("C1", "=SUM(A1:A3*A1:A3)")
book.save(here / "openpyxl.xlsx")

book = xlsxwriter.Workbook(here / "xlsxwriter.xlsx")
book.set_properties({"created": date})
sheet = book.add_worksheet()
for row, (value, formula) in enumerate([(2, "=A1*3"), (3, "=SUM(A1:A2)"), (4, '="total "&B2')]):
    sheet.write(row, 0, value)
    sheet.write_formula(row, 1, formula)
sheet.write_array_formula("C1:C1", "{=SUM(A1:A3*A1:A3)}")
book.close()
