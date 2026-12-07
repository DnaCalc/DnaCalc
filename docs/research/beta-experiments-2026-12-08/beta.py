"""Answer 10 amended first request (harvest 10 section 3), Excel vs engine (pt9a)."""
import sys, json, struct, math, collections
sys.path.insert(0, '/home/koderbot/codex-runs/pt9a')
import ts, eng
bits = lambda x: struct.unpack('>Q', struct.pack('>d', x))[0]
fb = lambda b: struct.unpack('>d', struct.pack('>Q', b))[0]
def W(c, n): b = bits(c); return [fb(b + j) for j in range(-(n // 2), n - n // 2)]
E = collections.defaultdict(list)
def add(f, lab, r): E[f].append((lab, r))
for k in range(3, 8):
    N = 2**k
    for d1 in range(1, N):
        d2 = N - d1
        add('FDIST', 'E1', [1, d1, d2]); add('F.DIST', 'E1', [1, d1, d2, True])
        add('BETA.DIST', 'E1', [d2 / N, d2 / 2, d1 / 2, True]); add('BETA.DIST', 'E1', [d1 / N, d1 / 2, d2 / 2, True])
for k in range(2, 41):
    add('FDIST', 'E1-ladder', [2.0**k - 1, 2, 2]); add('BETA.DIST', 'E1-ladder', [2.0**-k, 1, 1, True])
for i in range(257): add('FDIST', 'E2', [fb(0x3ff8000000000000 + i), 3, 5])
for d2 in [3, 5, 11, 16, 31]:
    for f in W(d2 / 2, 257): add('FDIST', 'E2-d1=2', [f, 2, d2])
for s in [53.25, 53.5, 53.75, 54, 54.25]:
    add('BETA.DIST', 'E3', [0.5, s, 1, True]); add('BETA.DIST', 'E3', [0.5, 1, s, True])
for k in range(1, 9):
    nu = 2**k - 1
    add('TDIST', 'E6-bridge', [1, nu, 2]); add('FDIST', 'E6-bridge', [1, 1, nu]); add('BETA.DIST', 'E6-bridge', [nu / (nu + 1), nu / 2, 0.5, True])
for t in W(math.sqrt(18), 257):
    add('TDIST', 'E6-df2', [t, 2, 2]); add('TDIST', 'E6-df2', [t, 2, 1])
for df in [4, 9, 25]:
    for j in range(49):
        p = 0.85 + j / 400; add('TINV', 'E7-ladder', [p, df]); add('BETAINV', 'E7-ladder', [p, df / 2, 0.5])
for k in range(20, 53):
    p = 1 - 2.0**-k
    for df in [2, 25]: add('TINV', 'E7-floor', [p, df])
    add('FINV', 'E7-floor', [p, 1, 2]); add('FINV', 'E7-floor', [p, 1, 25])
for p in W(0.85, 257):
    add('TINV', 'E7-0.85', [p, 25]); add('FINV', 'E7-0.85', [p, 1, 25])
    add('BETAINV', 'E7-0.85', [p, 0.5, 12.5]); add('BETAINV', 'E7-0.85', [p, 12.5, 0.5])
for j in list(range(-512, 513)) + [0x3fc87592efa642cb - 0x3fc87592efa6421e]:
    t = fb(0x3fc87592efa6421e + j); add('TDIST', 'E7-t', [t, 25, 2]); add('T.DIST.2T', 'E7-t', [t, 25])
add('BETAINV', 'E7-sharp', [2.0**-30, 1, 1]); add('FINV', 'E7-sharp', [1 - 2.0**-53, 2, 2])
for k in range(48, 81):
    p = 2.0**-k
    for df in [1, 2, 5, 25]: add('TINV', 'E7-sharp', [p, df])
    for d in [(1, 5), (2, 5), (5, 2)]: add('FINV', 'E7-sharp', [p, *d])
for f in [1, 2, 3, 7, 11, 31, 63]:
    for s in [1, 2, 3, 7, 11, 31, 63]:
        for p in [1/8, 3/8, 1/2, 5/8, 7/8]:
            add('NEGBINOM.DIST', 'E8', [f, s, p, True]); add('BETA.DIST', 'E8', [p, s, f + 1, True]); add('BINOM.DIST', 'E8', [f, f + s, 1 - p, True])
for c, n in [(0.5, 1000), (0.3, 100)]:
    for p in W(c, 257):
        add('BINOM.DIST', 'E8-win', [1, n, p, True]); add('BINOM.DIST', 'E8-win', [0, n, p, False]); add('BINOM.DIST', 'E8-win', [1, n, p, False])
        add('BETA.DIST', 'E8-win', [1 - p, n - 1, 2, True])
sh = [1, 2, 3, 4, 7, 8, 11, 16, 31]
for a in sh:
    for b in sh:
        for x in [j / 8 for j in range(1, 8)]:
            add('BETA.DIST', 'E10', [x, a, b, False]); add('BINOM.DIST', 'E10', [a - 1, a + b - 2, x, False])
for a in [0.5, 1, 2]:
    for b in [0.5, 1, 2]:
        for x in [0, 1]:
            for cum in [False, True]:
                add('BETA.DIST', 'E10-end', [x, a, b, cum]); add('BETA.DIST', 'E10-end', [-2 + 8 * x, a, b, cum, -2, 6])
for c in [1/16, 1/4, 9/16, 7/12]:
    for x in W(c, 257):
        add('BETA.DIST', 'E5-loader', [x, 3, 5, True]); add('BETA.DIST', 'E5-loader', [x, 3, 5, False])
        add('BINOM.DIST', 'E5-loader', [2, 6, x, False]); add('BINOM.DIST', 'E5-loader', [2, 6, x, True])
for c in [2/9, 1/2, 5/9]:
    for x in W(c, 257):
        add('BETA.DIST', 'E5-loader', [x, 3, 5, True]); add('BETA.DIST', 'E5-loader', [x, 3, 5, False])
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
