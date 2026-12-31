from dnacalc import Engine
with Engine() as e:
    b = e.new_workbook()
    b["A1:C1"] = [["Item","Units","Price"]]
    b["A2:C35"] = [[f"Pack {i-1}",1,15] for i in range(2,35)]+[["Bulk",10,150]]
    b["E1:H1"] = [["Quote","From sample","From sheet","Review"]]
    b["E2"] = "=" + "+".join(f"B{i}*C{i}" for i in range(2,36))
    b["E3"] = "=SUMPRODUCT(B2:B35,C2:C35)"
    for row in (2,3):
        b[f"F{row}"] = f'=FORMULA_OF("E{row}")'
        b[f"G{row}"] = f"=FORMULATEXT(E{row})"
        b[f"H{row}"] = f'=IF(EXACT(F{row},G{row}),"MATCH","CHECK")'
    b["E5:H5"] = [["Line count","Total","Copied total","Difference"]]
    b["E6"] = "=COUNT(B2:B35)"
    b["F6"] = "=E2"
    b["H6"] = "=F6-G6"
    cells=lambda ref: b.application.get("Range",ref)
    cells("A1:C35").ColumnWidth=8
    cells("D1").ColumnWidth=2
    cells("E1:H6").ColumnWidth=13
    cells("E5:H6").Font.Bold=True
    cells("F6:H6").NumberFormat="#,##0.00"
    print(len(b.formula("E2")),b["E2"],b["E3"],b["G2"][-12:])
    b.save("quote.xlsx")
