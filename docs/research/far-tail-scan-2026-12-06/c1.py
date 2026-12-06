import ts, eng, json, time
from collections import Counter, defaultdict
T = 2.0**-53
# cluster A: p = 0.9, k = n-1
rowsA = [(float(n-1), float(n), 0.9, True) for n in range(2, 601)]
# cluster B: q = j * 2^-53
ns = [2, 3, 5, 8, 13, 21, 34, 55, 89, 144, 233, 377, 610, 987, 1597, 2584]
rowsB = [(float(n-1), float(n), 1.0 - j*T, True) for j in range(1, 65) for n in ns]
ns2 = [2, 7, 30, 100, 1000, 20000]
rowsB2 = [(float(n-1), float(n), 1.0 - j*T, True) for j in range(65, 600) for n in ns2]
# dyadic p rows
rowsD = [(float(n-1), float(n), p, True) for p in (0.93359375, 0.9189453125) for n in range(2, 801)]
out = {}
for name, rows in (('A', rowsA), ('B', rowsB), ('B2', rowsB2), ('D', rowsD)):
    t = time.time()
    xl = ts.ask("BINOM.DIST", rows)
    en = eng.eng("BINOM.DIST", rows)
    out[name] = {'rows': [[ts.h(v) for v in r[:3]] for r in rows], 'xl': xl, 'eng': en}
    c = Counter(eng.ulp(e, x) for e, x in zip(en, xl))
    print(name, len(rows), 'secs %.0f' % (time.time() - t), 'match', c[0], dict((k, v) for k, v in sorted(c.items()) if k != 0))
json.dump(out, open('c1.json', 'w'))
d = out['B']; byj = defaultdict(int)
for r, e, x in zip(rowsB, d['eng'], d['xl']):
    if e != x: byj[round((1.0 - r[2]) / T)] += 1
print('B misses by j:', dict(byj))
d = out['B2']; byj = defaultdict(int)
for r, e, x in zip(rowsB2, d['eng'], d['xl']):
    if e != x: byj[round((1.0 - r[2]) / T)] += 1
print('B2 misses by j:', dict(byj))
d = out['D']
print('D misses:', [(r[1], r[2], eng.ulp(e, x)) for r, e, x in zip(rowsD, d['eng'], d['xl']) if e != x][:20])
