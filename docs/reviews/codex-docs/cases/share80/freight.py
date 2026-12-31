"""Allocate one freight bill between two branches with equal loads."""
from dnacalc import Engine

with Engine(locale="de-DE") as engine:
    w = engine.new_workbook()
    w["A1:E1"] = [["Branch", "Load", "Charge", "As number", "Check"]]
    w["A2:A5"] = ["East", "West", "Total", "Freight"]
    w["B3"] = 1200
    w["B2"] = '=TEXT(B3,"#.##0")'
    w["B5"] = 2002
    w["C2"] = "=ROUND(SHARES(B2:B3)*B5,2)"
    w["C4"] = "=SUM(C2:C3)"
    w["D2"] = "=VALUE(B2)"
    w["D3"] = "=B3"
    w["E2"] = "=ROUND(SHARES(D2:D3)*B5,2)"
    w["E4"] = "=SUM(E2:E3)"
    sheet = w.application.ActiveSheet
    sheet.get("Range","A1:E5").ColumnWidth = 15
    sheet.get("Range","C2:C4").NumberFormat = "0.00"
    sheet.get("Range","E2:E4").NumberFormat = "0.00"
    w.save("loads.xlsx")
