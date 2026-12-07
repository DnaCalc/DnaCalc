"""Answer 11 Y5: YIELD with off-coupon settlement, price ladders, all bases (pt9a, dc-6332.13)."""
import sys, json, datetime, collections; sys.path.insert(0, '.')
import ts, eng
def serial(d): return (d - datetime.date(1899, 12, 30)).days
tuples = [(datetime.date(2021, 2, 10), datetime.date(2026, 8, 15), 0.05, 2), (datetime.date(2020, 11, 3), datetime.date(2030, 1, 31), 0.0325, 4),
          (datetime.date(2021, 6, 17), datetime.date(2024, 12, 31), 0.0, 1), (datetime.date(2019, 9, 9), datetime.date(2041, 3, 1), 0.075, 2)]
rows = []
for s, m, r, f in tuples:
    for P in [90, 97, 100, 103, 110]:
        for j in range(-8, 9):
            for basis in range(5):
                rows.append([serial(s), serial(m), r, P * (1 + j * 2.0**-40), 100, f, basis])
xl, p = ts.ask('YIELD', rows, timeout=900); en = eng.eng('YIELD', rows)
d = [(r, a, b) for r, a, b in zip(rows, xl, en) if a != b]
print('Y5 YIELD', len(rows), 'differ', len(d), ts.builds(p)[0]); [print('  ', x) for x in d[:10]]
json.dump(dict(rows=rows, excel=xl, engine=en, build=ts.builds(p)[0]), open('y5.json', 'w'))
