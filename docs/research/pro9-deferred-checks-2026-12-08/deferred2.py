import sys, json, struct, math, datetime, collections; sys.path.insert(0, '/home/koderbot/codex-runs/pt9a')
import ts, eng
bits = lambda x: struct.unpack('>Q', struct.pack('>d', x))[0]
fb = lambda b: struct.unpack('>d', struct.pack('>Q', b))[0]
def serial(d): return (d - datetime.date(1899, 12, 30)).days
def addm(d, m): y, mo = divmod(d.month - 1 + m, 12); return datetime.date(d.year + y, mo + 1, d.day)
out = {}
def run(name, f, rows):
    try:
        xl, p = ts.ask(f, rows, timeout=900)
    except Exception as e:
        print(name, 'ERR', str(e)[:120]); return None
    en = eng.eng(f, rows)
    d = [(r, a, b) for r, a, b in zip(rows, xl, en) if a != b]
    print(name, f, len(rows), 'differ', len(d)); [print('  ', x) for x in d[:6]]
    out[name] = dict(function=f, rows=rows, excel=xl, engine=en, build=ts.builds(p)[0])
    return xl
# B.6: GAMMA.DIST cumulative at y = a and around it, a = 2..20, plus y = 30, 31
rows = []
for a in range(2, 21):
    for j in range(-64, 65): rows.append([fb(bits(float(a)) + j), a, 1, True])
    for y in [30, 31, 30.5]: rows.append([y, a, 1, True])
    for fa in [a - 0.5, a + 0.5]: rows.append([fa, fa, 1, True])
run('B.6', 'GAMMA.DIST', rows)
# Y1-c: YIELD cohort on coupon dates
rows = []
settle = datetime.date(2020, 1, 15)
for n in range(2, 21):
    for f in [1, 2, 4]:
        mat = addm(settle, n * 12 // f)
        for r in [0, 0.03125, 0.05, 0.0575, 0.125]:
            for j in [-4, -2, -1, 0, 1, 2, 3, 4]:
                rows.append([serial(settle), serial(mat), r, fb(0x4059000000000000 + j), 100, f, 0])
run('Y1-c', 'YIELD', rows)
json.dump(out, open('deferred2.json', 'w'))
