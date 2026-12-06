import ts, eng, json, random, math, subprocess, sys
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new4.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
random.seed(5)
def kind(h):
    if h.startswith('e:') or h.startswith('E:'): return 'err'
    if len(h) != 16: return 'other:' + h[:14]
    v = ts.f(h)
    return 'zero' if v == 0 else ('subnormal' if abs(v) < 2.2250738585072014e-308 else 'normal')
sets = {}
# F.DIST(x, d1, 2, TRUE) = z^(d1/2), z = d1 x / (d1 x + 2): target ln value t in (-760, -690)
rows = []
for i in range(3000):
    d1 = float(random.randint(2, 4000)); t = random.uniform(-760, -690)
    z = math.exp(t / (d1 / 2)); x = 2 * z / (d1 * (1 - z))
    rows.append((x, d1, 2.0, True))
sets['F.DIST(x, d1, 2, TRUE)'] = ('F.DIST', rows)
first = rows
# F.DIST.RT(x, 2, d2) = (d2/(d2+2x))^(d2/2)
rows = []
for i in range(3000):
    d2 = float(random.randint(2, 4000)); t = random.uniform(-760, -690)
    w = math.exp(t / (d2 / 2))
    if w < 1e-300: continue
    x = d2 * (1 - w) / (2 * w)
    if x < 1e300: rows.append((x, 2.0, d2))
sets['F.DIST.RT(x, 2, d2)'] = ('F.DIST.RT', rows)
sets['FDIST(x, 2, d2)'] = ('FDIST', rows)
# F.DIST(x, d1, 2, FALSE) density near the same region
sets['F.DIST(x, d1, 2, FALSE)'] = ('F.DIST', [(r[0], r[1], r[2], False) for r in sets['F.DIST(x, d1, 2, TRUE)'][1]])
# F.DIST with d2 = 4 (not a unit shape) in the same region, for contrast
rows = []
for i in range(2000):
    d1 = float(random.randint(2, 4000)); t = random.uniform(-760, -690)
    z = math.exp(t / (d1 / 2)); x = 4 * z / (d1 * (1 - z))
    rows.append((x, d1, 4.0, True))
sets['F.DIST(x, d1, 4, TRUE)'] = ('F.DIST', rows)
out = {}
for name, (fn, rows) in list(sets.items())[1:]:
    xl = ts.ask(fn, rows[:100]) + ts.ask(fn, rows[100:])
    en = run(fn, rows)
    tab = Counter((kind(x), kind(e), 'same' if (e == x or (kind(x) == 'err' and kind(e) == 'err')) else 'differ') for e, x in zip(en, xl))
    print(name); 
    for k, v in sorted(tab.items()): print('    excel %-9s engine %-9s %-6s %d' % (k + (v,)))
    out[name] = {'fn': fn, 'rows': [[eng.h(v) if not isinstance(v, bool) else v for v in r] for r in rows], 'xl': xl, 'eng': en}
json.dump(out, open('u1b.json', 'w'))
