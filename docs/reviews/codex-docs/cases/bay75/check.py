from bays import chart_for, inspect
from dnacalc import Engine
from itertools import permutations
from collections import Counter

counts = Counter()
for order in permutations("123"):
    for mask in range(8):
        for mode in ("before","after","explicit"):
            with Engine() as engine:
                book = engine.new_workbook()
                sheet = book.application.ActiveSheet
                cells = sheet.get("Range","A2:A4")
                cells.NumberFormat = "@"
                book["A1:B1"] = [["Bay","Pallets"]]
                book["A2:A4"] = list(order)
                book["B2:B4"] = [8,12,30]
                cells.NumberFormat = "General"
                book.calculate(True)
                if mode == "before":
                    chart = chart_for(sheet)
                for index,x in enumerate(order):
                    if mask & (1<<index):
                        book["A"+str(2+index)] = f'="{x}"'
                book.calculate(True)
                if mode != "before":
                    chart = chart_for(sheet)
                if mode == "explicit":
                    if chart.call("SeriesCollection").Count == 2:
                        chart.call("SeriesCollection",1).call("Delete")
                    chart.call("SeriesCollection",1).XValues = cells
                book.save("trial.xlsx")
            with Engine() as engine:
                book = engine.open_workbook("trial.xlsx")
                book.calculate(True)
                chart = book.application.ActiveSheet.call("ChartObjects",1).Chart
                x,y = inspect(chart)
                assert book["A2:A4"] == [[s] for s in order] and y == [8,12,30]
                assigned = dict(zip(map(int,x),y))
                assert len(assigned) == 3
                misplaced = sum(assigned[int(k)] != v for k,v in zip(order,y))
                counts[mode, "wrong" if misplaced else "right"] += 1
                counts[mode, "bays wrong"] += misplaced
                counts[mode, "two series"] += chart.call("SeriesCollection").Count == 2
for key in sorted(counts):
    print(*key, counts[key])
