"""Answer 9 ready experiments (harvest 9 section 3), 256-double windows, Excel vs engine (pt9a)."""
import sys, json, struct, math, collections
sys.path.insert(0, '/home/koderbot/codex-runs/pt9a')
import ts, eng
bits = lambda x: struct.unpack('>Q', struct.pack('>d', x))[0]
fb = lambda b: struct.unpack('>d', struct.pack('>Q', b))[0]
def W(c, n=256):
    b = bits(c); return [fb(b + j) for j in range(-n // 2, n // 2)] if c > 0 else [fb(b + j) for j in range(-n // 2, n // 2)]
E = collections.defaultdict(list)
# B.1a: shapes in W(a), x = ldexp(a, e), b = 1, cumulative and density
for a0 in [0.75, 1.75, 2.75, 5.5]:
    for a in W(a0, 64):
        for e in [-80, -96, -112]:
            for cum in [True, False]: E['GAMMA.DIST'].append(('B.1a', [math.ldexp(a, e), a, 1, cum]))
# B.1b: mean window W(1.1) at a = 2.75 and 5.5
for a in [2.75, 5.5]:
    for x in W(1.1, 128):
        for cum in [True, False]: E['GAMMA.DIST'].append(('B.1b', [x, a, 1, cum]))
# B.2: GAMMALN at 1 +- 2^-k and 2 +- 2^-k
for k in range(2, 53): E['GAMMALN'].append(('B.2', [1 + 2.0**-k]))
for k in range(2, 54): E['GAMMALN'].append(('B.2', [1 - 2.0**-k]))
for k in range(1, 52): E['GAMMALN'].append(('B.2', [2 + 2.0**-k]))
for k in range(1, 53): E['GAMMALN'].append(('B.2', [2 - 2.0**-k]))
# B.3a: x = 2 + j 2^-51
for j in range(-512, 512):
    if j: E['GAMMALN'].append(('B.3a', [2 + j * 2.0**-51]))
# B.3b: windows
for c in [1.625, 2.5, 0.7, 1.5, 3, 8]:
    for x in W(c, 128): E['GAMMALN'].append(('B.3b', [x]))
# B.4a: GAMMA(n + y), y = 1/4 + j 2^-49
for n in range(-9, 10):
    for j in range(0, 1024, 4):
        y = 0.25 + j * 2.0**-49; E['GAMMA'].append(('B.4a', [n + y]))
# B.4b: consecutive doubles from 0.25: GAMMA(y), GAMMA(1+y)
for j in range(512):
    y = fb(bits(0.25) + j); E['GAMMA'].append(('B.4b', [y])); E['GAMMA'].append(('B.4b', [1 + y]))
# B.4c: windows around 1.5, -0.5, -1.5, -2.5, -3.5
for c in [1.5, -0.5, -1.5, -2.5, -3.5]:
    for x in W(c, 256): E['GAMMA'].append(('B.4c', [x]))
# B.4d
for c in [fb(0x3c9cd2b297d889bc), fb(0x3ca0000000000000), fb(0x3cb0000000000000)]:
    for x in W(c, 256): E['GAMMA'].append(('B.4d', [x]))
# B.5a: GAMMA vs GAMMALN windows
for c in [1.25, 1.5, 1.75]:
    for x in W(c, 256): E['GAMMA'].append(('B.5a', [x])); E['GAMMALN'].append(('B.5a', [x]))
# B.7a: means, CHIDIST(2y,3), CHIDIST(2y,5), GAMMA.DIST(y, 1.5, 1, TRUE), (y, 2.5, 1, TRUE)
for m in [25/16, 9/4, 49/16, 25/4, 49/4]:
    for y in W(m, 128):
        E['CHIDIST'].append(('B.7a', [2 * y, 3])); E['CHIDIST'].append(('B.7a', [2 * y, 5]))
        E['GAMMA.DIST'].append(('B.7a', [y, 1.5, 1, True])); E['GAMMA.DIST'].append(('B.7a', [y, 2.5, 1, True]))
# B.7b
for a in [2.3, 2.75, 5.3]:
    for c in [a + 0.25, a + 1, 30.5]:
        for y in W(c, 64): E['GAMMA.DIST'].append(('B.7b', [y, a, 1, True]))
for y in W(1.1, 128): E['GAMMA.DIST'].append(('B.7b', [y, 0.75, 1, True]))
# B.8c: POISSON(0, m, TRUE/FALSE), EXP(-m), CHIDIST(2m, 2)
for m in W(60.01467269596327, 128):
    E['POISSON.DIST'].append(('B.8c', [0, m, True])); E['POISSON.DIST'].append(('B.8c', [0, m, False]))
    E['CHIDIST'].append(('B.8c', [2 * m, 2])); E['EXP'].append(('B.8c', [-m]))
# C.3: GAMMA(-m) and GAMMA(m), m = n + t, t = 1/4 + j 2^-45
for n in [10, 16, 32, 64, 128, 170]:
    for j in range(0, 1024, 4):
        m = n + 0.25 + j * 2.0**-45; E['GAMMA'].append(('C.3', [m])); E['GAMMA'].append(('C.3', [-m]))
out = []
for f, items in E.items():
    rows = [r for _, r in items]
    xl, p = ts.ask(f, rows, timeout=1800); bl = ts.builds(p)
    en = eng.eng(f, rows)
    nd = 0
    for (lab, r), a, b, build in zip(items, xl, en, bl):
        out.append(dict(function=f, label=lab, args=[a if isinstance(a, bool) else ts.h(a) for a in r], excel=a, engine=b, build=build))
        nd += a != b
    print(f, len(rows), 'differ', nd, flush=True)
json.dump(out, open('answers.json', 'w'))
c = collections.Counter((o['function'], o['label']) for o in out if o['excel'] != o['engine'])
for k, v in sorted(c.items()): print('diff', k, v)
print('builds', collections.Counter(o['build'] for o in out))
