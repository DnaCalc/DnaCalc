"""Compare entering the literal closure with entering the date shown in the source."""
from dnacalc import Engine

for style in ("words","iso","long"):
    with Engine() as engine:
        book = engine.open_workbook("blank.xlsx")
        for row,year in [(2,2029),(3,2030)]:
            addr = "A"+str(row)
            book.enter(addr,f"31 Jan {year}" if style!="iso" else f"{year}-01-31")
            cell = book.application.get("Range",addr)
            if style=="long":
                cell.NumberFormat = "d-mmm-yyyy"
            book.enter("B"+str(row),cell.Text)
            print(style,cell.Text,book[addr],book["B"+str(row)],engine.VALUE(cell.Text))
        book.calculate(True)
        print(book["D3:F3"],book["E4"])
        book.save("py-"+style+".xlsx")
