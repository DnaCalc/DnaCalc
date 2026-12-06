import ts, eng, json, random, math, subprocess, sys
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new4.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
def lu(a, b): return math.exp(random.uniform(math.log(a), math.log(b)))
random.seed(int(sys.argv[1]) if len(sys.argv) > 1 else 1)
N = 40000
sets = {
 'T.DIST.2T': [(lu(1e-6, 300), float(random.choice([1, 2, 3, 4, 5, 7, 10, 30, 100, 1000, 1e5, 1e7]) if random.random() < 0.5 else int(lu(1, 1e6)))) for i in range(N)],
 'T.DIST.RT': [(lu(1e-6, 300), float(int(lu(1, 1e6)))) for i in range(N)],
 'T.DIST': [(random.choice([-1, 1]) * lu(1e-6, 300), float(int(lu(1, 1e6))), True) for i in range(N)],
 'F.DIST.RT': [(lu(1e-4, 1e4), float(int(lu(1, 3000))), float(int(lu(1, 3000)))) for i in range(N)],
 'F.DIST': [(lu(1e-4, 1e4), float(int(lu(1, 3000))), float(int(lu(1, 3000))), True) for i in range(N)],
}
out = {}
for fn, rows in sets.items():
    probe = ts.ask(fn, rows[:200])            # small first batch: stop at the first refusal
    xl = probe + ts.ask(fn, rows[200:], chunk=10000)
    en = run(fn, rows)
    c = Counter(); bad = []
    for r, e, x in zip(rows, en, xl):
        if e == x or (x.startswith('e:') and e.startswith('E:')): continue
        u = eng.ulp(e, x) if not (x.startswith('e:') or e.startswith('E:')) else None
        c['err' if u is None else ('1' if abs(u) == 1 else ('2-4' if abs(u) <= 4 else '5+'))] += 1
        bad.append(([eng.h(v) if not isinstance(v, bool) else v for v in r], x, e))
    print(fn, len(rows), 'differ', len(bad), dict(c)); sys.stdout.flush()
    out[fn] = bad
json.dump(out, open('t1.json', 'w'))
