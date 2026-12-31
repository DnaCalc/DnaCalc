import datetime
import dnacalc

for year in [2026, 2027]:
    at = datetime.datetime(year, 12, 24, 9, 30)
    with dnacalc.Engine(now=at, macros=dnacalc.GUARDED) as engine:
        book = engine.open_workbook("check.xlsm")
        book.application.call("Run", "Module1.Ring")
        print(year, engine.TODAY(), book["B4:D4"])
        book.save(f"python-{year}.xlsm")
