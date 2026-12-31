import datetime
import dnacalc

for day, name in [(24, "old"), (25, "book")]:
    with dnacalc.Engine(now=datetime.datetime(2026, 12, day, 9, 30)) as engine:
        book = engine.new_workbook()
        book["A1"] = '=HSTACK("Due",IF(TODAY()<DATE(2026,12,25),100,125))'
        print(name, book["A1:B1"])
        book.save(name + ".xlsx")
