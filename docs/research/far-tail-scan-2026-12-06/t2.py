import ts, eng, json, random, math, subprocess, sys
sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib')
import mpmath as mp
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new5.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
def kind(h):
    if h.startswith('e:'): return 'xlerr'
    if h.startswith('E:NotImpl'): return 'REFUSED'
    if h.startswith('E:'): return 'err'
    if len(h) != 16: return 'other'
    v = ts.f(h)
    return 'zero' if v == 0 else ('subnormal' if abs(v) < 2.2250738585072014e-308 else 'normal')
random.seed(11)
mp.mp.dps = 25
# far tails: choose df, then t so that the one-tail probability is about 10^-u, u in 295..330
base = []
for i in range(1500):
    df = float(random.choice([3, 10, 30, 100, 672, 3000, 20000]) if random.random() < 0.6 else random.randint(1, 5000))
    u = random.uniform(295, 330)
    # solve ln tail ~ -(df/2) ln(1 + t^2/df) - ... roughly by bisection on the exact tail
    lo, hi = 1.0, 1e160
    for it in range(200):
        m = math.sqrt(lo * hi)
        x = mp.mpf(df) / (mp.mpf(df) + mp.mpf(m) ** 2)
        tail = mp.betainc(mp.mpf(df) / 2, mp.mpf(1) / 2, 0, x, regularized=True) / 2
        if mp.log10(tail) > -u: lo = m
        else: hi = m
        if hi / lo < 1.0000001: break
    base.append((m, df))
sets = {'T.DIST(-t, df, TRUE)': ('T.DIST', [(-t, df, True) for t, df in base]),
        'T.DIST.RT(t, df)': ('T.DIST.RT', base),
        'T.DIST.2T(t, df)': ('T.DIST.2T', base),
        'TDIST(t, df, 1)': ('TDIST', [(t, df, 1.0) for t, df in base]),
        'TDIST(t, df, 2)': ('TDIST', [(t, df, 2.0) for t, df in base])}
out = {}
for name, (fn, rows) in sets.items():
    xl = ts.ask(fn, rows[:100]) + ts.ask(fn, rows[100:])
    en = run(fn, rows)
    tab = Counter((kind(x), kind(e), 'same' if e == x or (kind(x) == 'xlerr' and kind(e) == 'err') else 'differ') for e, x in zip(en, xl))
    print(name)
    for k, v in sorted(tab.items()): print('    excel %-9s engine %-9s %-6s %d' % (k + (v,)))
    out[name] = {'fn': fn, 'rows': [[eng.h(v) if not isinstance(v, bool) else v for v in r] for r in rows], 'xl': xl, 'eng': en}
json.dump(out, open('t2.json', 'w'))
