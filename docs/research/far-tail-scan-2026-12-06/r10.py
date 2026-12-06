import ts, eng, json, random, math, subprocess, sys
from collections import Counter
OLD = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new2.bin'; NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new6.bin'
def run(fn, rows, binp):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
def same(e, x): return e == x or (x.startswith('e:') and e.startswith('E:Calc'))
random.seed(77)
rows = []
for i in range(120000):
    n = random.randint(2, 64); s = random.randint(0, n - 1)
    p = round(random.uniform(0.001, 0.999), 3) if random.random() < 0.7 else random.uniform(0.001, 0.999)
    rows.append((float(n), p, float(s), float(n - 1)))
xl = ts.ask("BINOM.DIST.RANGE", rows, chunk=20000)
for lab, b in (('before today (c62f5e990)', OLD), ('now', NEW)):
    en = run("BINOM.DIST.RANGE", rows, b)
    c = Counter()
    for r, e, x in zip(rows, en, xl):
        if same(e, x): continue
        c['err' if (x.startswith('e:') or e.startswith('E:')) else ('1' if abs(eng.ulp(e, x)) == 1 else '2+')] += 1
    print('BINOM.DIST.RANGE(n<=64, p, s, n-1), 120,000 rows:', lab, 'differ', sum(c.values()), dict(c))
left = [([eng.h(v) for v in r], x, e) for r, e, x in zip(rows, en, xl) if not same(e, x)]
for r, x, e in left[:8]: print('   ', [ts.f(v) for v in r], x, e[:20])
json.dump(left, open('r10-left.json', 'w'))
