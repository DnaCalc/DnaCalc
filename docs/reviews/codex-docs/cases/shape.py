import dnacalc
e=dnacalc.Engine()
sales=[[10,20,30],[2,3,4]]
print(e.ROWS(sales),e.COLUMNS(sales))
b=e.new_workbook()
b["A1:B3"]=sales
b["D1"]="=SUMPRODUCT(A1:A3,B1:B3)"
print(b["A1:B3"],b["D1"])
b.save("sales.xlsx")
e.close()
e=dnacalc.Engine()
b=e.open_workbook("sales.xlsx")
print(b["A1:B3"],b["D1"])
b["A1:B3"]=[[10,2],[20,3],[30,4]]
print(b["D1"])
e.close()
