import ts, json, random, subprocess, os
from collections import Counter
import eng
def run(binp, fn, rows):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
OLD = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe.bin'; NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new.bin'
random.seed(8)
# BINOM.DIST.RANGE(n, p, s, n-1) at p = 0.9 and near 1; BINOMDIST legacy; BINOM.DIST re-score
rr = [(float(n), 0.9, float(s), float(n - 1)) for n in range(2, 260) for s in sorted({0, 1, n // 2, n - 1})]
rr += [(float(n), 1.0 - j * 2.0**-53, float(s), float(n - 1)) for n in (5, 34, 144, 987) for j in (2, 12, 40, 56, 3, 7) for s in (0, 1, n // 2)]
xl = ts.ask("BINOM.DIST.RANGE", rr)
for name, b in (('before', OLD), ('after', NEW)):
    en = run(b, "BINOM.DIST.RANGE", rr)
    c = Counter(eng.ulp(e, x) if not x.startswith('e') and not e.startswith('E') else 'err' for e, x in zip(en, xl))
    print('BINOM.DIST.RANGE s2 = n-1:', name, c[0], 'of', len(rr), {k: v for k, v in c.items() if k != 0})
old = run(OLD, "BINOM.DIST.RANGE", rr)
json.dump({'rows': [[ts.h(v) for v in r] for r in rr], 'xl': xl, 'before': old}, open('c3-range.json', 'w'))
# BINOMDIST legacy name, same arm
c1 = json.load(open('c1.json'))
rows = [tuple(r) + (True,) for r in c1['A']['rows'][:200] + c1['B']['rows'][:200]]
xl2 = ts.ask("BINOMDIST", rows)
for name, b in (('before', OLD), ('after', NEW)):
    en = run(b, "BINOMDIST", rows)
    print('BINOMDIST:', name, sum(1 for e, x in zip(en, xl2) if e == x), 'of', len(rows))
# all five sets through the committed-code binary
tot = 0; ok = 0
rnd = json.load(open('c2-rand.json'))
for nm, d in (('A', c1['A']), ('B', c1['B']), ('B2', c1['B2']), ('D', c1['D']), ('R', rnd)):
    en = run(NEW, "BINOM.DIST", [tuple(r) + (True,) for r in d['rows']])
    ok += sum(1 for e, x in zip(en, d['xl']) if e == x); tot += len(en)
print('BINOM.DIST five sets, final code:', ok, 'of', tot)
