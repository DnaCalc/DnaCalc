"""Answer 11 I5-c: IRR d17/d19 frontier (pt9a, dc-6332.13)."""
import sys, json, struct, subprocess; sys.path.insert(0, '.')
import ts, eng
fb = lambda b: struct.unpack('>d', struct.pack('>Q', b))[0]
d17 = [-1000, 1, 1, 1, 1, 1200]; d19 = [-1000, 0.001, 0.01, 0.1, 1, 10, 100, 1000]
guesses = [1, 1.5, 1.75, 1.875, 1.9375, 2, 2.0625, 2.125, 2.25, 2.5, 3] + [fb(0x4000000000000000 + j) for j in range(-32, 33) if j]
rows = []
for flows in [d17, d19]:
    for s in [2.0**-20, 1, 2.0**20]:
        v = ('col', [x * s for x in flows])
        for g in guesses: rows.append([v, g])
        rows.append([v]); rows.append([v, 0.1])
xl, p = ts.ask('IRR', rows, timeout=900); en = eng.eng('IRR', rows)
d = [(i, a, b) for i, (a, b) in enumerate(zip(xl, en)) if a != b]
print('I5-c IRR', len(rows), 'differ', len(d), ts.builds(p)[0])
for i, a, b in d[:10]: print('  ', rows[i][1:] if len(rows[i]) > 1 else 'omitted', a, b)
# the two frozen targets at guess 2.0, scale 1
for flows, name in [(d17, 'd17'), (d19, 'd19')]:
    i = rows.index([('col', [x * 1 for x in flows]), 2])
    print(name, 'guess 2.0: excel', xl[i], 'engine', en[i])
json.dump(dict(rows=[[r[0][1]] + r[1:] for r in rows], excel=xl, engine=en, build=ts.builds(p)[0]), open('i5c.json', 'w'))
