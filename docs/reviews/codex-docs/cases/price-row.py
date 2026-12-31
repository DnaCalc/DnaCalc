from dnacalc import Engine, Missing
from dnacalc.functions import HLOOKUP

prices = [[100, 200, 300], [500, 1000, 1500]]
with Engine() as engine:
    book = engine.new_workbook()
    book["A1:C2"] = prices
    for row, (last, suffix) in enumerate([
        ([], ""), ([Missing], ","), ([False], ",FALSE"), ([True], ",TRUE")
    ], 4):
        book[f"A{row}"] = HLOOKUP(250, prices, 2, *last)
        book[f"B{row}"] = f"=HLOOKUP(250,A1:C2,2{suffix})"
    book.save("python.xlsx")
with Engine() as engine:
    print(engine.open_workbook("python.xlsx")["A4:B7"])
