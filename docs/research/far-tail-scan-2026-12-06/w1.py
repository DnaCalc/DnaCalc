import ts, eng, json, random, math, subprocess, sys
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new11.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
try:
    print('BETADIST probe:', ts.ask('BETADIST', [(0.3, 2.0, 3.0)]))
except Exception as e:
    print('BETADIST still refused:', str(e)[:90]); sys.exit(0)
random.seed(404)
rows = []
for i in range(30000):
    a = math.exp(random.uniform(math.log(0.5), math.log(40))); b = math.exp(random.uniform(math.log(0.5), math.log(40)))
    A = random.choice([0.0, 1.0, -3.0, 10.0, random.uniform(-100, 100)]); W = random.choice([1.0, 2.0, 3.0, 10.0, random.uniform(0.01, 1000)])
    u = random.uniform(0.02, 0.98)
    rows.append((A + u * W, a, b, A, A + W))
xl = ts.ask('BETADIST', rows[:200])
xl += ts.ask('BETADIST', rows[200:], chunk=5000)
en = run('BETADIST', rows)
c = Counter(); bad = []
for r, e, x in zip(rows, en, xl):
    if e == x or (x.startswith('e:') and e.startswith('E:Calc')): continue
    u = eng.ulp(e, x) if len(x) == 16 and len(e) == 16 else None
    c['err' if u is None else ('1' if abs(u) == 1 else ('2-4' if abs(u) <= 4 else '5+'))] += 1
    bad.append(([eng.h(v) for v in r], x, e))
print('BETADIST with bounds, 30,000 rows: differ', len(bad), dict(c))
by = Counter()
for r, x, e in bad:
    v = [ts.f(t) for t in r]
    by[('A=0' if v[3] == 0 else 'A!=0', 'W=1' if v[4] - v[3] == 1 else 'W!=1')] += 1
print(dict(by))
json.dump(bad, open('w1.json', 'w'))
