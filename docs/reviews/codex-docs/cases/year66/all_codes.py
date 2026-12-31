"""One account pair per day, no actual dates in the input lists."""
from datetime import date, datetime, timedelta
from dnacalc import Engine

for year in [2026, 2027, 2028]:
    with Engine(now=datetime(year, 1, 1, 12), processor="amd") as e:
        for prefix in ["", "R-"]:
            doubled = 0
            for i in range(365):
                key = prefix + (date(2027, 1, 1) + timedelta(i)).strftime("%m-%d")
                codes = [key, key+"-27"]
                amounts = [750,250]
                merged = year == 2027 and not prefix
                bills = [e.SUMIF(codes, k, amounts) for k in codes]
                counts = [e.COUNTIF(codes, k) for k in codes]
                assert bills == ([1000,1000] if merged else amounts), (codes,bills)
                assert counts == ([2,2] if merged else [1,1]), (codes,counts)
                assert [e.XLOOKUP(k, codes, amounts) for k in codes] == amounts
                doubled += sum(bills) == 2000
            print(year, prefix or "plain", doubled, "of 365 doubled")
