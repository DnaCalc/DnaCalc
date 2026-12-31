"""Replay a fixed calculation using its NOW result. All clock inputs are numbers."""
from dnacalc import Engine

amount = "=IF(NOW()>=DATE(2026,12,24)+TIME(9,0,0),1200,0)"
clock_format = "yyyy-mm-dd hh:mm"

def run(tag, use_1904, clock):
    with Engine(date_1904=use_1904, now=clock, processor="amd", seed=7) as engine:
        reading = engine.NOW()
        preview = engine.formula(amount)
        book = engine.new_workbook()
        book.application.ActiveWorkbook.Date1904 = use_1904
        book["A1:C1"] = [["As of", "Due", "Preview"]]
        book["A2"] = '=TEXT(NOW(),"yyyy-mm-dd hh:mm")'
        book["B2"] = amount
        book["C2"] = preview.value
        book.calculate(True)
        print(tag, clock, reading, engine.TEXT(reading, clock_format), book["A2:C2"])
        book.save("py-" + tag + ".xlsx")
        return reading

with Engine() as standard:
    start = standard.DATE(2026, 12, 24) + standard.TIME(9, 30, 0)
for use_1904 in (False, True):
    year = "1904" if use_1904 else "1900"
    captured = run(year, use_1904, start)
    run(year + "-replay", use_1904, captured)
    run(year + "-repeat", use_1904, start)
