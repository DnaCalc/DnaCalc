"""Explain totals that use one reference, a list of references or a range."""
import dnacalc
with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:B4"] = [["Branch","Sales"],["North",150],["South",200],["North",65]]
    book.application.get("Range","A1:B4").call("AutoFilter",1,"North")
    formulas = ['=SUM(SUBTOTAL(109,OFFSET(B2,{0;1;2},0)))',
                '=SUM(OFFSET(B2,{0;1;2},0))',
                '=SUM(INDIRECT({"B2";"B3";"B4"}))',
                '=SUBTOTAL(109,B2:B4)',
                '=SUM(OFFSET(B2,0,0,3,1))',
                '=SUM(B2:B4)']
    for row,formula in enumerate(formulas,6):
        book["B"+str(row)] = formula
    book.calculate(True)
    book.save("sales.xlsx")
    book.close()
    again = engine.open_workbook("sales.xlsx")
    again.calculate(True)
    for row in range(6,12):
        address = "B"+str(row)
        print(again.formula(address),again[address])
        try:
            print("Final",again.steps(address)[-1].value)
        except dnacalc.ExcelError as exc:
            print("Refused",exc)
