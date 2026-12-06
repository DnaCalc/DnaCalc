"""Second far-tail scan: shape variants. For each case the engine's edge of the normal range is bisected in a scan
variable u (increasing into the tail), 40 rows are sampled around it and asked. Prints only disagreeing kinds."""
import ts, eng, json, random, math, subprocess, sys
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new9.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
DBL_MIN = 2.2250738585072014e-308
def kind(h):
    if h.startswith('e:'): return 'err' + h[2:]
    if h.startswith('E:NotImpl'): return 'REFUSED'
    if h.startswith('E:'): return 'err#' + ('DIV/0!' if 'Div0' in h else ('NUM!' if 'Num' in h else '?'))
    if len(h) != 16: return 'other'
    v = ts.f(h)
    return 'zero' if v == 0 else ('subnormal' if abs(v) < DBL_MIN else 'normal')
C = []
def case(label, fn, build, lo, hi): C.append((label, fn, build, lo, hi))
for nn in (0.0, 1.0, 5.0):
    case('BESSELK order %g' % nn, 'BESSELK', lambda u, nn=nn: (u, nn), 10.0, 2000.0)
case('GAMMA at -(k+0.5)', 'GAMMA', lambda u: (-(math.floor(u) + 0.5),), 20.0, 400.0)
case('GAMMA at -(k+0.25)', 'GAMMA', lambda u: (-(math.floor(u) + 0.25),), 20.0, 400.0)
case('EXPONDIST pdf', 'EXPONDIST', lambda u: (u, 1.0, False), 10.0, 2000.0)
case('NORMDIST pdf', 'NORMDIST', lambda u: (u, 0.0, 1.0, False), 2.0, 100.0)
case('NORMDIST cdf', 'NORMDIST', lambda u: (-u, 0.0, 1.0, True), 2.0, 100.0)
case('NORMSDIST', 'NORMSDIST', lambda u: (-u,), 2.0, 100.0)
case('LOGNORMDIST', 'LOGNORMDIST', lambda u: (1 / u, 0.0, 1.0), 10.0, 1e30)
case('POISSON mass k=3', 'POISSON', lambda u: (3.0, u, False), 10.0, 1e4)
case('PV(9, n, 0, -1)', 'PV', lambda u: (9.0, float(math.floor(u)), 0.0, -1.0), 10.0, 400.0)
case('PV(0.5, n, 0, -1)', 'PV', lambda u: (0.5, float(math.floor(u)), 0.0, -1.0), 100.0, 3000.0)
case('FV(-0.9, n, 0, -1)', 'FV', lambda u: (-0.9, float(math.floor(u)), 0.0, -1.0), 10.0, 400.0)
case('NPV(r, 1)', 'NPV', lambda u: (u, 1.0), 1e10, 1e300)
case('POWER(10, -u)', 'POWER', lambda u: (10.0, -u), 10.0, 400.0)
case('POWER(u, -7)', 'POWER', lambda u: (u, -7.0), 1e10, 1e60)
case('EXP(-u^1)*', 'SINH', lambda u: (-1 / u,), 1e300, 1.7e308)
case('HYPGEOM.DIST mass', 'HYPGEOM.DIST', lambda u: (float(math.floor(u)), 400.0, 500.0, 100000.0, False), 10.0, 400.0)
case('HYPGEOM.DIST cdf upper', 'HYPGEOM.DIST', lambda u: (0.0, 300.0, 100000.0 - math.floor(u), 100000.0, True), 10.0, 99000.0)
case('BINOM.DIST.RANGE single', 'BINOM.DIST.RANGE', lambda u: (100.0, 1 / u, 10.0), 1e2, 1e300)
case('ERFC large', 'ERFC', lambda u: (u,), 2.0, 100.0)
case('GAUSS? PHI', 'PHI', lambda u: (-u,), 2.0, 100.0)
case('STANDARDIZE tiny', 'STANDARDIZE', lambda u: (1 / u, 0.0, 1e200), 1e50, 1e107)
case('DB', 'DDB', lambda u: (1.0, 0.0, 5000.0, float(math.floor(u)), 3000.0), 10.0, 5000.0)
case('IMPOWER? QUOTIENT', 'MOD', lambda u: (1 / u, 1.0), 1e300, 1.7e308)
case('ATAN2 tiny', 'ATAN2', lambda u: (u, 1 / u), 1e150, 1e154)
case('CHISQ.TEST? COMBIN', 'COMBINA', lambda u: (float(math.floor(u)), 2.0), 10.0, 1e6)
random.seed(8)
out = {}; clean = 0
for label, fn, build, lo, hi in C:
    l, h = lo, hi
    first = kind(run(fn, [build(l)])[0])
    if first != 'normal': print('%-36s skipped (engine %s at the start)' % (label, first)); continue
    for it in range(90):
        m = math.sqrt(l * h)
        if kind(run(fn, [build(m)])[0]) == 'normal': l = m
        else: h = m
        if h / l < 1 + 1e-12: break
    us = [l * math.exp(random.uniform(-0.01, 0.01) * math.log(hi / lo) if random.random() < 0.3 else random.uniform(-0.03, 0.12) * max(0.05, math.log(l) / 20)) for i in range(40)]
    rows = [build(u) for u in us]
    rows = [r for r in rows if all(isinstance(v, bool) or (v == v and abs(v) < 1.7e308 and (v == 0 or abs(v) > 2.3e-308)) for v in r)]
    try: xl = ts.ask(fn, rows)
    except Exception as err: print('%-36s ASK FAILED %s' % (label, str(err)[:70])); continue
    en = run(fn, rows)
    tab = Counter((kind(x), kind(e)) for e, x in zip(en, xl))
    if any(a != b for (a, b) in tab):
        print('%-36s <<< %s' % (label, ' '.join('%s/%s:%d' % (a, b, n) for (a, b), n in sorted(tab.items()))))
        out[label] = {'fn': fn, 'rows': [[eng.h(v) if not isinstance(v, bool) else v for v in r] for r in rows], 'xl': xl, 'eng': en}
    else: clean += 1
print('clean cases:', clean, 'of', len(C))
json.dump(out, open('s4.json', 'w'))
