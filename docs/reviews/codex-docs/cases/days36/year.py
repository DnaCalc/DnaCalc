"""Compare the next workday with a Monday to Friday calendar for every day of 2027."""
from datetime import date, timedelta
from dnacalc import Engine

for mode in (1900, 1904):
    with Engine(date_1904=mode == 1904) as engine:
        accounts = [engine.open_workbook(f"bill-{y}.xlsx") for y in (1900, 1904)]
        functions = [book.application.WorksheetFunction for book in accounts]
        for year, local in zip((1900, 1904), functions):
            epoch = date(1899,12,30) if year == 1900 else date(1904,1,1)
            different = early = weekend = 0
            for day in range(365):
                ref = date(2027,1,1) + timedelta(days=day)
                tomorrow = ref + timedelta(days=1)
                while tomorrow.weekday() > 4:
                    tomorrow += timedelta(days=1)
                due = (tomorrow - epoch).days
                invoice = (ref - epoch).days
                direct = engine.WORKDAY(invoice,1)
                via = local.call("WorkDay",invoice,1)
                assert due == via, (mode,year,ref,due,via)
                different += due != direct
                early += due > direct
                weekend += (epoch + timedelta(days=direct)).weekday() > 4
            print(mode,year,"different",different,"early",early,"weekend",weekend)
