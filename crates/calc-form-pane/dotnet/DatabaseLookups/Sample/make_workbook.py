"""Writes "Database Lookups sample.xlsx", which uses Prices.accdb beside it. python3 make_workbook.py OUT.xlsx"""
import sys
from openpyxl import Workbook
from openpyxl.styles import Alignment, Font, PatternFill
from openpyxl.utils import get_column_letter as L
from openpyxl.workbook.defined_name import DefinedName
from openpyxl.worksheet.properties import PageSetupProperties
from openpyxl.worksheet.formula import ArrayFormula

CODES = ["ALDER", "BIRCH", "CEDAR", "ELM", "FIR", "HAZEL", "JUNIPER", "LARCH", "MAPLE", "OAK", "PINE", "WILLOW"]
MONTHS = 36
BIG, BOLD, GREY = Font(size=16, bold=True), Font(bold=True), Font(color="666666")
INPUT = PatternFill("solid", fgColor="FFF6D6")
DB = "_xll.DB."  # how a workbook file stores the name of an add-in's function

w = Workbook()
s = w.active
s.title = "Start"
s.column_dimensions["A"].width, s.column_dimensions["B"].width = 24, 85
s["A1"], s["A1"].font = "Database Lookups: a sample", BIG
s["A2"], s["A2"].font = "The funds and their prices are made up.", GREY
s["A4"], s["B4"] = "Database file", "Prices.accdb"
s["A5"], s["B5"] = "Read again", 1
s["A6"], s["B6"] = "Prices, by fund and day", f'={DB}INDEX(B4,"Prices",,B5)'
s["A7"], s["B7"] = "Funds, by code", f'={DB}INDEX(B4,"Funds",,B5)'
s["A8"], s["B8"] = "Latest message", f"={DB}LASTERROR()"
s["B4"].fill = s["B5"].fill = INPUT
s["B5"].alignment = Alignment(horizontal="left")
for r in range(4, 9): s.cell(r, 1).font = BOLD
for r, line in enumerate([
    "Load the add-in DatabaseLookups.xll, then open this workbook. If cells show #NAME?, the add-in was not loaded yet: load it and press Ctrl+Alt+F9.",
    "Keep Prices.accdb in the same folder as this workbook, or type its whole path in B4.",
    "Change the number in B5 to read the database again after somebody has changed it.",
    "Sheet Month ends: one lookup in each cell, the last price on or before the date.",
    "Sheet Exact days: one lookup in each cell, the price of exactly that day, empty when there is none.",
    "Sheet One block: the values of Month ends again, from one array formula. This is much faster for a large block.",
], 10):
    s.cell(r, 2, line).alignment = Alignment(wrap_text=True, vertical="top")
    s.row_dimensions[r].height = 32 if len(line) > 85 else 16
w.defined_names["Prices"] = DefinedName("Prices", attr_text="Start!$B$6")
w.defined_names["Funds"] = DefinedName("Funds", attr_text="Start!$B$7")

def sheet(name, title, first_day, next_day, rows, cell):
    s = w.create_sheet(name)
    s["A1"], s["A1"].font = title, BIG
    s["A4"], s["A4"].font = "Date", BOLD
    s.column_dimensions["A"].width = 13
    for i, code in enumerate(CODES):
        c = L(2 + i)
        s.column_dimensions[c].width = 13
        s[f"{c}4"], s[f"{c}4"].font = code, BOLD
        s[f"{c}3"], s[f"{c}3"].font = f'={DB}SEEK(Funds,"Name",{c}4)', GREY
        s[f"{c}3"].alignment = Alignment(wrap_text=True, vertical="bottom")
        s[f"{c}4"].alignment = Alignment(horizontal="right")
    s.row_dimensions[3].height = 32
    for r in range(5, 5 + rows):
        s[f"A{r}"] = first_day if r == 5 else next_day.format(r - 1)
        s[f"A{r}"].number_format = "yyyy-mm-dd"
        for i in range(len(CODES)):
            c = L(2 + i)
            if cell: s[f"{c}{r}"] = cell.format(c=c, r=r)
            s[f"{c}{r}"].number_format = "0.00"
    s.freeze_panes = "B5"
    return s

sheet("Month ends", "Last price on or before each month end", "=DATE(2023,1,31)", "=EOMONTH(A{0},1)", MONTHS,
      f'=_xlfn.IFNA({DB}SEEKLAST(Prices,"Price",{{c}}$4,$A{{r}}),"")')
sheet("Exact days", "Price of exactly that day", "=DATE(2025,11,3)", "=WORKDAY(A{0},1)", 40,
      f'=_xlfn.IFNA({DB}SEEK(Prices,"Price",{{c}}$4,$A{{r}}),"")')
g = sheet("One block", "The same month ends from one array formula", "=DATE(2023,1,31)", "=EOMONTH(A{0},1)", MONTHS, None)
end = f"{L(1 + len(CODES))}{4 + MONTHS}"
g["B5"] = ArrayFormula(f"B5:{end}", f'={DB}GRID(Prices,"Price",B4:{L(1 + len(CODES))}4,A5:A{4 + MONTHS},TRUE)')
g["A2"], g["A2"].font = f"=\"Cells that differ from Month ends: \"&SUMPRODUCT(--(B5:{end}<>'Month ends'!B5:{end}))", GREY
for s in w:
    s.sheet_view.showGridLines = False
    s.page_setup.orientation, s.page_setup.fitToHeight, s.sheet_properties.pageSetUpPr = "landscape", 0, PageSetupProperties(fitToPage=True)
w.save(sys.argv[1])
