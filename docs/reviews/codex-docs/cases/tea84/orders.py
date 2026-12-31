"""Compare keeping a note with finding the order again after sorting."""
from dnacalc import Engine
from itertools import permutations
from collections import Counter

counts = Counter()
for units in permutations([10, 20, 30]):
    for reverse in (False, True):
        for refresh in (False, True):
            with Engine() as engine:
                book = engine.open_workbook("dispatch.xlsx")
                app = book.application
                book["B2:B4"] = list(units)
                note = app.get("Range", "A3").Comment
                assert note.call("Text") == "HOLD for payment"
                app.get("Range", "A2:C4").call("Sort", app.get("Range", "B2"), 2 if reverse else 1)
                names = [v for v, in book["A2:A4"]]
                assert book["B2:B4"] == [[v] for v in sorted(units, reverse=reverse)]
                if refresh:
                    note = app.get("Range", "A" + str(names.index("Tea") + 2)).Comment
                try:
                    note.call("Text", "PAID - send")
                except Exception as why:
                    counts[refresh, str(why)] += 1
                    continue
                book.save("trial.xlsx")
                book.close()
                book = engine.open_workbook("trial.xlsx")
                for i, name in enumerate(names, 2):
                    result = book.application.get("Range", f"A{i}").Comment
                    if result is not None and result.call("Text") == "PAID - send":
                        counts[refresh, name] += 1
print(counts)
