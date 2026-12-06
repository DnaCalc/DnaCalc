"""Map the #DIV/0! region of BINOM.DIST.RANGE(n, p, s, n-1) in the variable n*ln(p)."""
import ts, json, math, sys
rows = []; meta = []
ns = (3, 8, 20, 50, 90, 221, 400, 1500, 20000)
for n in ns:
    for i in range(500):
        t = -690.0 - i * 0.25           # n ln p from -690 down to -815
        p = math.exp(t / n)
        mean = n * p
        for s in sorted({1, 2, min(n - 1, int(mean + 4 * math.sqrt(mean) + 2))}):
            if s <= n - 1:
                rows.append((float(n), p, float(s), float(n - 1))); meta.append((n, t, s))
xl = ts.ask("BINOM.DIST.RANGE", rows, chunk=20000)
json.dump({'rows': [[ts.h(v) for v in r] for r in rows], 'xl': xl, 'meta': meta}, open('r4.json', 'w'))
from collections import defaultdict
by = defaultdict(list)
for m, x in zip(meta, xl): by[(m[0], m[2])].append((m[1], x))
for (n, s), v in sorted(by.items()):
    d = [t for t, x in v if x == 'e:#DIV/0!']
    oth = sorted({x for t, x in v if x.startswith('e:') and x != 'e:#DIV/0!'})
    if d: print('n=%6d s=%5d  #DIV/0! for n ln p from %.2f down to %.2f (%d of %d points) %s' % (n, s, max(d), min(d), len(d), len(v), oth))
    else: print('n=%6d s=%5d  no #DIV/0! (%d points) %s' % (n, s, len(v), oth))
