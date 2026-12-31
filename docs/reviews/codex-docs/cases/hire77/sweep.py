"""Three-hour hires, with a one-minute overrun as a control. No file exchange."""
from collections import Counter
from hire import Engine, setup

def trial(day, hour, minute, capture):
    with Engine() as engine:
        book = engine.new_workbook()
        start = f"{hour-3:02}:00"
        end = f"{hour:02}:{minute:02}"
        sheet = setup(book, day, start, end)
        original = book["B7"]
        check = book["B8"]
        cells = sheet.get("Range", capture)
        test = sheet.Scenarios.call("Add", "Hire", cells)
        test.call("Show")
        book.calculate(True)
        assert check == book["B8"] == (450 if minute == 0 else 600)
        print(day or "time", start, end, capture, original, book["B7"], check, flush=True)
        return original, book["B7"]

for day in ("24 Dec 2026 ", ""):
    for capture in ("B3", "B2:B3"):
        for minute in (0, 1):
            results = Counter(trial(day, hour, minute, capture) for hour in range(3, 24))
            print("Totals", day or "time", capture, minute, results, flush=True)
