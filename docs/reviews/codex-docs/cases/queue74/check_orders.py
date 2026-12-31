"""Check the label of each surviving order after removing one of three."""
from itertools import product
from collections import Counter
from dnacalc import Engine

orders = ["Red", "Blue", "Gold"]
quantities = [8, 12, 30]
for operation in ["Delete", "Hide", "Delete later row"]:
    counts = Counter()
    for ok in product([True, False], repeat=3):
        for index in range(3):
            with Engine() as engine:
                book = engine.open_workbook("queue.xlsx")
                book["C2:C4"] = [50 if allow else 1 for allow in ok]
                app = book.application
                row = app.get("Range", "A" + str(index + 2)).EntireRow
                if operation == "Hide":
                    row.Hidden = True
                elif operation == "Delete":
                    row.call("Delete")
                else:
                    app.get("Range", "A" + str(index + 20)).EntireRow.call("Delete")
                book.calculate(True)
                book.save("trial.xlsx")
            with Engine() as engine:
                book = engine.open_workbook("trial.xlsx")
                book.calculate(True)
                chart = book.application.ActiveSheet.call("ChartObjects", 1).Chart
                series = chart.call("SeriesCollection", 1)
                kept = [i for i in range(3) if i != index or operation == "Delete later row"]
                assert series.XValues == [[orders[i] for i in kept]]
                assert series.Values == [[quantities[i] for i in kept]]
                labels = [series.call("Points", k + 1).DataLabel.Text for k in range(len(kept))]
                expected = ["SHIP" if ok[i] else "WAIT" for i in kept]
                counts["orders"] += 1
                counts["all correct"] += labels == expected
                for label, want in zip(labels, expected):
                    if label != want:
                        counts["blank" if not label else label + " instead of " + want] += 1
    print(operation, dict(counts))
