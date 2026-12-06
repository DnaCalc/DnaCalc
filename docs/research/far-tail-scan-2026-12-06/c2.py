import ts, eng, json, random, math, subprocess, os
from collections import Counter
BIN = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_b.bin'
def run(rows, v):
    text = '\n'.join('BINOM.DIST ' + ' '.join(r[:3]) + ' T' for r in rows) + '\n'
    e = dict(os.environ)
    if v is not None: e['FBL5_B'] = str(v)
    return subprocess.run([BIN], input=text, capture_output=True, text=True, env=e, check=True).stdout.split('\n')[:len(rows)]
c1 = json.load(open('c1.json'))
if not os.path.exists('c2-rand.json'):
    random.seed(606)
    rows = []
    for i in range(6000):
        n = int(math.exp(random.uniform(math.log(2), math.log(200000))))
        q = math.exp(random.uniform(math.log(1e-13), math.log(0.0999)))
        rows.append((float(n - 1), float(n), 1.0 - q, True))
    xl = ts.ask("BINOM.DIST", rows)
    json.dump({'rows': [[ts.h(v) for v in r[:3]] for r in rows], 'xl': xl}, open('c2-rand.json', 'w'))
rnd = json.load(open('c2-rand.json'))
sets = [('A p=0.9', c1['A']), ('B ties j<=64', c1['B']), ('B2 j 65..599', c1['B2']), ('D dyadic', c1['D']), ('random q<0.1', rnd)]
print('%-10s' % 'form', ' '.join('%16s' % n for n, _ in sets))
for v in (None, 4, 14, 2, 6, 16, 20):
    line = []
    for name, d in sets:
        en = run(d['rows'], v)
        line.append('%6d/%-6d' % (sum(1 for e, x in zip(en, d['xl']) if e == x), len(en)))
    print('%-10s' % ('master' if v is None else 'B=%d' % v), ' '.join('%16s' % l for l in line))
