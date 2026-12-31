"""Check the guide's 15 significant digits against both processor settings."""
import math
from dnacalc import Engine
from soft_x87 import ln

rows = [(100, "LN"), (121.78, "LN"), (1062.99, "LN"), (3598.73, "LN"), (19.4131, "TAN")]
exports = []
for processor in ("intel", "amd"):
    with Engine(processor=processor, locale="en-US") as engine:
        book = engine.new_workbook()
        book["A1:E1"] = [["Input", "Call", "At 15 digits", "Intel export", "Review"]]
        app = book.application
        for address, width in [("A1", 12), ("B1", 9), ("C1:D1", 21), ("E1", 11)]:
            app.get("Range", address).ColumnWidth = width
        for i, (x, name) in enumerate(rows, 2):
            book[f"A{i}:B{i}"] = [[x, name]]
            book[f"C{i}"] = f"={name}(A{i})"
            fmt = "0." + "0" * (14 if name == "LN" else 15)
            cell = app.get("Range", f"C{i}")
            cell.NumberFormat = fmt
            actual = book[f"C{i}"]
            if name == "LN":
                assert actual == ln(x, processor)
            assert actual == engine(name, x)
            text = cell.Text
            assert text == engine.TEXT(actual, fmt)
            if processor == "intel":
                exports.append((actual, text))
            old, label = exports[i-2]
            book[f"D{i}"] = label
            book[f"E{i}"] = f'=IF(EXACT(TEXT(C{i},"{fmt}"),D{i}),"Match","Check")'
            distance = abs(actual - old) / math.ulp(old)
            print(processor, name, x, actual, distance, text, label, book[f"E{i}"])
        book.save(processor + ".xlsx")
