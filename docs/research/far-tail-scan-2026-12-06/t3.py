import ts, eng, json, random, math, subprocess, sys
from collections import Counter, defaultdict
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new5.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
DBL_MIN = 2.2250738585072014e-308
def val(h): return ts.f(h) if len(h) == 16 else float('nan')
def kind(h):
    if h.startswith('e:'): return 'xlerr'
    if h.startswith('E:NotImpl'): return 'REFUSED'
    if h.startswith('E:'): return 'err'
    v = ts.f(h)
    return 'zero' if v == 0 else ('subnormal' if abs(v) < DBL_MIN else 'normal')
dfs = [1.0, 2.0, 3.0, 7.0, 40.0, 2001.0, 2002.0, 2500.0, 5000.0, 100000.0, 10000000.0]
def bis(level):
    lo = {d: 1.0 for d in dfs}; hi = {d: 1e300 for d in dfs}
    for it in range(1100):
        mid = {d: math.sqrt(lo[d] * hi[d]) for d in dfs}
        r = run("T.DIST.2T", [(mid[d], d) for d in dfs])
        for d, h in zip(dfs, r):
            v = val(h)
            if v == v and v >= level: lo[d] = mid[d]
            else: hi[d] = mid[d]
        if all(hi[d] / lo[d] < 1 + 1e-15 for d in dfs): break
    return lo
t2 = bis(2 * DBL_MIN); t1 = bis(DBL_MIN); t0 = bis(5e-324)
random.seed(4)
base = []
for d in dfs:
    for i in range(40):
        f = random.random()
        base.append((t2[d] + f * (t1[d] - t2[d]), d, 'half subnormal'))          # 2T in (DBL_MIN, 2 DBL_MIN)
    for i in range(30):
        f = random.random()
        base.append((t1[d] * (t0[d] / t1[d]) ** f if t0[d] > t1[d] else t1[d] * (1 + 1e-3 * f), d, '2T subnormal'))
sets = {'T.DIST(-t, df, TRUE)': ('T.DIST', [(-t, d, True) for t, d, z in base]), 'T.DIST.RT(t, df)': ('T.DIST.RT', [(t, d) for t, d, z in base]), 'T.DIST.2T(t, df)': ('T.DIST.2T', [(t, d) for t, d, z in base])}
out = {}
for name, (fn, rows) in sets.items():
    xl = ts.ask(fn, rows)
    en = run(fn, rows)
    tab = defaultdict(Counter)
    for (t, d, zone), e, x in zip(base, en, xl): tab[(d, zone)][kind(x) + '/' + kind(e)] += 1
    print(name, ' (excel/engine)')
    for k in sorted(tab): print('   df=%-9d %-15s %s' % (k[0], k[1], dict(tab[k])))
    out[name] = {'fn': fn, 'rows': [[eng.h(v) if not isinstance(v, bool) else v for v in r] for r in rows], 'xl': xl, 'eng': en}
json.dump(out, open('t3.json', 'w'))
