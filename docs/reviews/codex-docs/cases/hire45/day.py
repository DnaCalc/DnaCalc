"""Compare typed calendar dates with re-entry of the starting serial, at 96 start times."""
from collections import Counter
from datetime import datetime, timedelta
from dnacalc import Engine

with Engine(locale="en-US") as engine:
    book = engine.new_workbook()
    book["A1:F1"] = [["Start", "End", "Re-entered", "Original", "Re-entered bill", "Whole seconds"]]
    for j in range(96):
        n = j + 2
        start = datetime(2026, 12, 24) + timedelta(minutes=j*15)
        book.enter(f"A{n}", start.strftime("%m/%d/%Y %H:%M"))
        book.enter(f"B{n}", (start + timedelta(days=1)).strftime("%m/%d/%Y %H:%M"))
        book.enter(f"C{n}", repr(book[f"A{n}"]))
        book[f"D{n}"] = f"=CEILING(B{n}-A{n},1)*375"
        book[f"E{n}"] = f"=CEILING(B{n}-C{n},1)*375"
        book[f"F{n}"] = f"=CEILING(ROUND((B{n}-C{n})*86400,0)/86400,1)*375"
    book.calculate(True)
    print(Counter(tuple(r) for r in book["D2:F97"]))
    book.save("daily.xlsx")
