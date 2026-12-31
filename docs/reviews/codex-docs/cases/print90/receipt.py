from dnacalc import Engine
with Engine() as e:
    b=e.new_workbook()
    b["A1:B4"]=[["Item","Price"],["Coffee",4],["Tea",2.5],["Milk",1.25]]
    b["A5"]="Total"
    b["B5"]="=SUM(B2:B4)"
    b["A6"]="Calculation"
    b.application.get("Range","A1:B6").ColumnWidth=18
    b.application.get("Range","B2:B5").NumberFormat="0.00"
    b.save("receipt.xlsx")
