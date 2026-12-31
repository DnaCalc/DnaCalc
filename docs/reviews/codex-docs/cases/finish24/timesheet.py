from datetime import datetime
from dnacalc import Engine

def make(path, millis):
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:B5"] = [
            ["Started", datetime(2026, 12, 31, 16)],
            ["Finished", datetime(2026, 12, 31, 23, 59, 59, millis * 1000)],
            ["Hours", None], ["Hourly rate", 75], ["Pay", None],
        ]
        book["B3"] = "=ROUND((B2-B1)*24,2)"
        book["B5"] = "=B3*B4"
        app = book.application
        app.get("Range", "A1:A5").ColumnWidth = 18
        app.get("Range", "B1:B5").ColumnWidth = 36
        app.get("Range", "B1:B2").NumberFormat = "yyyy-mm-dd hh:mm:ss.000"
        print(path, app.get("Range", "B2").Text, book["B3"], book["B5"])
        book.save(path)

if __name__ == "__main__":
    make("timesheet.xlsx", 800)
    make("earlier.xlsx", 400)
    make("whole.xlsx", 0)
