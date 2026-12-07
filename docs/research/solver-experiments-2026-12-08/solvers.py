"""Answer 11 ready experiments (harvest 11 section 3), asked of Excel and of the engine (pt9a probe)."""
import sys, json, struct, math, datetime, collections
sys.path.insert(0, '/home/koderbot/codex-runs/pt9a')
import ts, eng
B = lambda s: struct.unpack('>d', bytes.fromhex(s.replace('0x', '')))[0]
nu = lambda x: math.nextafter(x, math.inf); nd = lambda x: math.nextafter(x, -math.inf)
def serial(d): return (d - datetime.date(1899, 12, 30)).days
def addm(d, m):
    y, mo = divmod(d.month - 1 + m, 12); return datetime.date(d.year + y, mo + 1, d.day)
E = collections.defaultdict(list)  # function -> [(label, row)]
# YIELD
for p in ['0x4059000000000002', '0x4058fffffffffffe']: E['YIELD'].append(('Y1-a', [44013, 44562, 0.05, p, 100, 2, 0]))
p0 = 100 + 2**-19
for r in ['0x3fa9999999999999', '0x3fa999999999999a']:
    for p in [nd(p0), p0, nu(p0)]: E['YIELD'].append(('Y1-d', [44013, 44562, r, p, 100, 2, 0]))
for d in [0.0000364, 0.00003645, 0.00003646, 0.0000365]:
    for p in [100 + d, 100 - d]: E['YIELD'].append(('Y2', [44013, 44562, 0.05, p, 100, 2, 0]))
for t in [(44197, 45292, 0.025, 1), (44013, 44562, 0.05, 2), (44287, 44562, 0.1, 4)]:
    for p in [100.00003, 100.00006]: E['YIELD'].append(('Y3', [t[0], t[1], t[2], p, 100, t[3], 0]))
for R in [97, 100, 128]:
    for k in [-10, -9]:
        for s in [1, -1]: E['YIELD'].append(('Y4-zero', [44013, 44562, 0, R * (1 + s * 2.0**k), R, 2, 0]))
for R, c in [(50, 0.03125), (100, 0.0625), (200, 0.125)]:
    for s in [1, -1]: E['YIELD'].append(('Y4-coupon', [44013, 44562, c, R * (1 + s * 2.0**-24), R, 2, 0]))
for j in [-16, -4, -1, 0, 1, 4, 16]: E['YIELD'].append(('Y4-annual', [44197, 45658, 0.0325, 97 + j * 2.0**-20, 97, 1, 4]))
for p, R in [(25, 100), (80, 100)]:
    for k in [-500, -40, -20, 0, 20, 40, 500]: E['YIELD'].append(('Y6-b', [44197, 44927, 0, p * 2.0**k, R * 2.0**k, 1, 0]))
# IRR
g0 = int('3fcae147ae147ae1', 16)
for s in [2.0**-20, 1, 2.0**20]:
    for j in range(-32, 33):
        E['IRR'].append(('I1', [('col', [-1000 * s, 1210 * s]), struct.pack('>Q', g0 + j).hex()]))
E['IRR'] += [('I2', [('col', [-1, 2]), 1 + 2**-16]), ('I2', [('col', [-2.0**20, 2.0**21]), 1 + 2**-16])]
E['IRR'].append(('I3', [('col', [-2.0**-40, 0, 2.0**-38]), 0]))
for s in [2.0**-20, 1, 2.0**20]:
    for g in [0, -0.5, 0.5]: E['IRR'].append(('I4', [('col', [s, -4 * s, 4 * s]), g]))
for v in [[1, -3, 2], [-1, 3, -2]]: E['IRR'].append(('I5-a', [('col', v), '0x3fd5555555555555']))
for g in [-3, -2, -1, nd(-1.0), nu(-1.0)]: E['IRR'].append(('I5-b', [('col', [1, 0, -4]), g]))
# BINOM.INV / CRITBINOM
q1 = [(1, .5, .5), (2, .5, .75), (3, .5, .125), (5, .5, 0.49999999999999994), (5, .5, .5), (5, .5, 0.50000000000000011), (1, .5, .5)]
qd = [(0, .5, .5), (-.5, .5, .5), (1, .5, 0), (1, .5, 1)] + [(1, p, .5) for p in [0, 1, 5e-324, nd(1.0)]] + [(1, .5, p) for p in [5e-324, nd(1.0)]]
for f in ['BINOM.INV', 'CRITBINOM']:
    for r in q1: E[f].append(('Q1', list(r)))
    for r in qd: E[f].append(('Q2-dom', list(r)))
# CUMIPMT / CUMPRINC (L3)
for f in ['CUMIPMT', 'CUMPRINC']:
    for s, e in [(1, 1), (2, 2), (1, 2), (2, 127), (1, 127)]: E[f].append(('L3', [0.0013616417420825142, 127, 220.63364505898258, s, e, 1]))
    for s, e in [(1, 1), (2, 2), (1, 2), (2, 17), (1, 17)]: E[f].append(('L3-frac', [0.75, 17.5, 1.75, s, e, 1]))
# DURATION / MDURATION (F1, D5)
for f in ['DURATION', 'MDURATION']:
    E[f].append(('F1', [44256, 44562, 0, 0, 2, 0])); E[f].append(('F1', [44256, 44927, 0, 0, 2, 0]))
    settle = datetime.date(2021, 1, 1)
    for n in [3, 4, 7, 8, 15, 16]:
        E[f].append(('D5', [serial(settle), serial(addm(datetime.date(2021, 3, 1), 6 * (n - 1))), 0, 0, 2, 0]))
# PRICE (F2, F3, F4)
Rs = [1, 3, 7, 100, 1.0000000000000002, 0.99999999999999989]
for y in [0, 0.20055555505885014, 0.20055555505885017]:
    for R in Rs:
        for b in [2, 3]: E['PRICE'].append(('F2', [46463, 47859, 0, y, R, 2, b]))
for y in [0.02, 0.06, 0.20055555505885014, 5.1]:
    for R in Rs: E['PRICE'].append(('F3', [44256, 47119, 0, y, R, 2, 0]))
for m in [1, 2, 3, 5, 7, 11, 13, 17]:
    for y in [2, 6, 510]:
        for R in Rs: E['PRICE'].append(('F4', [44256, serial(addm(datetime.date(2021, 3, 1), 6 * m)), 0, y, R, 2, 0]))
out = []
for f, items in E.items():
    rows = [r for _, r in items]
    xl, p = ts.ask(f, rows); bl = ts.builds(p)
    en = eng.eng(f, rows)
    for (lab, r), a, b, build in zip(items, xl, en, bl):
        out.append(dict(function=f, label=lab, args=[a if isinstance(a, (tuple, list)) else a for a in r], excel=a, engine=b, build=build))
    diff = sum(1 for (lab, r), a, b in zip(items, xl, en) if a != b)
    print(f, len(rows), 'differ', diff)
def enc(x):
    if isinstance(x, tuple): return ['col', [ts.h(v) for v in x[1]]]
    if isinstance(x, bool) or x is None: return x
    return ts.h(x)
for o in out: o['args'] = [enc(a) for a in o['args']]
json.dump(out, open('answers.json', 'w'), indent=0)
for o in out:
    if o['excel'] != o['engine']: print(o['function'], o['label'], o['args'], 'excel', o['excel'], 'engine', o['engine'])
print('builds', collections.Counter(o['build'] for o in out))
