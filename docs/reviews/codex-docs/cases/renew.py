import datetime
import dnacalc

for source in ("standard.xlsx", "epoch.xlsx"):
    with dnacalc.Engine() as engine:
        @engine.function
        def RENEWAL(end: datetime.date):
            return "Renew" if end < datetime.date(2026, 1, 1) else "Current"

        @engine.function
        def END_DATE(end: datetime.date):
            return end.isoformat()

        book = engine.open_workbook(source)
        book["A2"] = "=DATE(2026,12,24)"
        book["B2"] = '=TEXT(A2,"yyyy-mm-dd")'
        book["C2"] = '=IF(A2<DATE(2026,1,1),"Renew","Current")'
        book["D2"] = "=END_DATE(A2)"
        book["E2"] = "=RENEWAL(A2)"
        print(source, book["A2:E2"])
        book.save("py-" + source)
