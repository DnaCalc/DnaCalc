"""Create the invoice template with two timely payments and no closure dates yet."""
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:F1"] = [["Office off","Billing off","Paid","Due","Fee","Off year"]]
    app = book.application
    app.get("Range","A1:F4").ColumnWidth = 13
    app.get("Range","C2:D3").NumberFormat = "yyyy-mm-dd"
    for row,year in [(2,2029),(3,2030)]:
        book[f"C{row}"] = f"=DATE({year},2,1)"
        book[f"D{row}"] = f"=WORKDAY(DATE({year},1,30),1,B$2:B$3)"
        book[f"E{row}"] = f'=IF(B{row}="","",IF(C{row}>D{row},75,0))'
        book[f"F{row}"] = f'=IF(B{row}="","",YEAR(B{row}))'
    book["D4"] = "Total fees"
    book["E4"] = "=SUM(E2:E3)"
    book.save("blank.xlsx")
