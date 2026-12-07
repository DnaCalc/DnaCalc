"""Answer 10 E4, E5 and E10 as held-out checks for BETA.DIST (pt9a, dc-6332.13). Moderate shapes only."""
import sys, json, struct, math, collections; sys.path.insert(0, '.')
import ts, eng
bits = lambda x: struct.unpack('>Q', struct.pack('>d', x))[0]
fb = lambda b: struct.unpack('>d', struct.pack('>Q', b))[0]
def W(c, n): b = bits(c); return [fb(b + j) for j in range(-(n // 2), n - n // 2)]
sets = collections.OrderedDict()
r = []
for a, b in [(2, 3), (0.5, 2.5), (5, 1.5), (7, 11), (1.5, 0.75)]:
    for z in [j / 16 for j in range(1, 16)]:
        for w in [2.0**-10, 1, 2.0**10, 3, 5]:
            for cum in [False, True]: r.append([w * z, a, b, cum, 0, w])
        for A, B in [(-2, 6), (1, 3), (-1e3, 1e3), (0.1, 0.7)]:
            for cum in [False, True]: r.append([A + z * (B - A), a, b, cum, A, B])
sets['E10'] = r
r = []
for a in W(15, 128): r.append([15 / 16, a, 0.5, True])
for b in W(40, 128): r.append([1 / 32, 3, b, True])
for s in W(100, 128): r.append([511 / 1024, s, s, True])
for x in W(0.0875, 128): r.append([x, 5, 8, True])
for a, b in [(2, 5), (5, 2), (3, 7)]:
    for c in [a / (a + b), (a + 1) / (a + b + 2)]:
        for x in W(c, 64): r.append([x, a, b, True])
for x in W(0.03, 128): r.append([x, 120, 140, True])
sets['E5'] = r
r = []
for a, b in [(0.5, 0.5), (0.5, 3), (2, 0.5), (3, 7), (0.1, 20), (20, 0.1), (1.5, 1.5), (7, 2), (0.9, 0.9)]:
    for e in range(40, 81, 4):
        for x in W(2.0**-e, 8):
            r.append([x, a, b, True]); r.append([x, a, b, False])
sets['E4'] = r
out = {}
for name, rows in sets.items():
    try:
        xl, p = ts.ask('BETA.DIST', rows, timeout=900)
    except Exception as e:
        print(name, 'ERR', str(e)[:120]); continue
    en = eng.eng('BETA.DIST', rows)
    d = [(rr, a, b) for rr, a, b in zip(rows, xl, en) if a != b]
    print(name, len(rows), 'differ', len(d), flush=True); [print('  ', x) for x in d[:8]]
    out[name] = dict(rows=rows, excel=xl, engine=en, build=ts.builds(p)[0])
json.dump(out, open('e4e5e10.json', 'w'))
