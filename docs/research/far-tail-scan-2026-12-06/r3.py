"""Edges of BINOM.DIST.RANGE(n, p, s, n-1) = #DIV/0!: is it exactly 'the top mass p^n is a non-zero subnormal' on the upper-tail route?"""
import ts, eng, json, random, math, subprocess, sys, struct
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new2.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
def nxt(x, k):
    return struct.unpack('>d', struct.pack('>q', struct.unpack('>q', struct.pack('>d', x))[0] + k))[0]
DBL_MIN = 2.2250738585072014e-308
def top(n, ps): return [ts.f(v) for v in run("BINOM.DIST", [(float(n), float(n), p, False) for p in ps])]
def bis(n, pred, lo, hi):
    for it in range(70):
        m = (lo + hi) / 2
        if m == lo or m == hi: break
        if pred(top(n, [m])[0]): hi = m
        else: lo = m
    return lo, hi
random.seed(3)
rows = []; meta = []
for n in (50, 90, 221, 400, 790, 1500, 5000, 30000):
    # upper edge: top crosses DBL_MIN (below -> subnormal); lower edge: top becomes 0
    lo1, hi1 = bis(n, lambda w: w >= DBL_MIN, 1e-12, 0.9999)
    lo0, hi0 = bis(n, lambda w: w > 0.0, 1e-12, 0.9999)
    for edge, (a, b) in (('normal', (lo1, hi1)), ('zero', (lo0, hi0))):
        for k in range(-6, 7):
            p = nxt(b, k)
            mean = n * p
            for s in (1, max(1, int(mean)), min(n - 1, int(mean + 3 * math.sqrt(mean) + 2)), n - 1):
                rows.append((float(n), p, float(s), float(n - 1))); meta.append((n, edge, k, s))
# second upper tail with other shapes: s2 = n-2, n-3 at the same p (is a subnormal tail there an error too?)
for n in (90, 400, 1500):
    lo1, hi1 = bis(n, lambda w: w >= DBL_MIN, 1e-12, 0.9999)
    for f in (0.5, 0.8, 0.95, 0.99, 1.0):
        p = lo1 * f
        for s2 in (n - 2, n - 3, n - 1, n):
            for s in (1, int(n * p) + 2, n - 5):
                if s <= s2:
                    rows.append((float(n), p, float(s), float(s2))); meta.append((n, 's2=%d' % (s2 - n), f, s))
xl = ts.ask("BINOM.DIST.RANGE", rows, chunk=20000)
en = run("BINOM.DIST.RANGE", rows)
tp = top_all = [ts.f(v) for v in run("BINOM.DIST", [(r[0], r[0], r[1], False) for r in rows])]
lower = [ts.f(v) if not v.startswith('E') else float('nan') for v in run("BINOM.DIST", [(r[2] - 1, r[0], r[1], True) for r in rows])]
tab = Counter()
for r, m, x, e, w, lo in zip(rows, meta, xl, en, tp, lower):
    kind = 'zero' if w == 0 else ('subnormal' if w < DBL_MIN else 'normal')
    s2k = 'n-1' if r[3] == r[0] - 1 else ('n' if r[3] == r[0] else 'n-2/3')
    tab[(s2k, 'lower>0.9' if lo > 0.9 else 'lower<=0.9', kind, 'DIV0' if x == 'e:#DIV/0!' else ('number' if not x.startswith('e:') else x))] += 1
for k, v in sorted(tab.items()): print(k, v)
json.dump({'rows': [[ts.h(v) for v in r] for r in rows], 'xl': xl, 'eng': en, 'top': tp, 'lower': lower}, open('r3.json', 'w'))
