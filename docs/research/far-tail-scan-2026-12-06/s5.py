"""Second far-tail scan: shape variants. For each case the engine's edge of the normal range is bisected in a scan
variable u (increasing into the tail), 40 rows are sampled around it and asked. Prints only disagreeing kinds."""
import ts, eng, json, random, math, subprocess, sys
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new11.bin'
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
case('PRODUCT(1e-200, 1/u)', 'PRODUCT', lambda u: (1e-200, 1 / u), 1e50, 1e130)
case('SUMSQ(1/u)', 'SUMSQ', lambda u: (1 / u,), 1e100, 1e165)
case('EXPON.DIST cdf tiny product', 'EXPON.DIST', lambda u: (1 / u, 1e-150, True), 1e100, 1e175)
case('EXPON.DIST pdf tiny rate', 'EXPON.DIST', lambda u: (1e-200, 1 / u, False), 1e250, 1e305)
case('NORM.DIST pdf huge sd', 'NORM.DIST', lambda u: (u * 1e300, 0.0, 1e300, False), 1.0, 30.0)
case('NORM.DIST pdf sd=1e305', 'NORM.DIST', lambda u: (u * 1e300, 0.0, 1e305, False), 1.0, 1e7)
case('GAMMA.DIST cdf huge scale', 'GAMMA.DIST', lambda u: (1e-4 / u, 2.0, 1e150, True), 1.0, 1e100)
case('GAMMA.DIST pdf huge scale', 'GAMMA.DIST', lambda u: (1.0, 2.0, u, False), 1e100, 1e160)
case('GAMMA.DIST pdf a=1 huge scale', 'GAMMA.DIST', lambda u: (u, 1.0, 1e300, False), 1e290, 1.7e308)
case('WEIBULL.DIST pdf huge scale', 'WEIBULL.DIST', lambda u: (1.0, 2.0, u, False), 1e100, 1e160)
case('LOGNORM.DIST pdf huge x', 'LOGNORM.DIST', lambda u: (u, 0.0, 30.0, False), 1e100, 1.7e308)
case('LOGNORM.DIST pdf huge sd', 'LOGNORM.DIST', lambda u: (1e200, 0.0, u, False), 1.0, 1e120)
case('CHISQ.DIST pdf df=4 tiny x', 'CHISQ.DIST', lambda u: (1 / u, 4.0, False), 1e200, 1e307)
case('F.DIST pdf (x,6,3) tiny x', 'F.DIST', lambda u: (1 / u, 6.0, 3.0, False), 1e100, 1e160)
case('BETA.DIST pdf scaled', 'BETA.DIST', lambda u: (0.5, 2.0, 3.0, False, 0.0, u), 1e100, 1.7e308)
case('T.DIST.2T huge df', 'T.DIST.2T', lambda u: (u, 1e9), 5.0, 100.0)
case('NORM.S.DIST pdf', 'NORM.S.DIST', lambda u: (u, False), 5.0, 100.0)
case('POISSON.DIST mass tiny mean', 'POISSON.DIST', lambda u: (2.0, 1 / u, False), 1e100, 1e160)
case('BINOM.DIST mass (1, n, tiny p)', 'BINOM.DIST', lambda u: (2.0, 3.0, 1 / u, False), 1e100, 1e160)
case('NEGBINOM.DIST mass tiny p', 'NEGBINOM.DIST', lambda u: (1.0, 2.0, 1 / u, False), 1e100, 1e160)
case('HYPGEOM.DIST mass far', 'HYPGEOM.DIST', lambda u: (float(math.floor(u)), 900.0, 1000.0, 1000000.0, False), 10.0, 900.0)
case('GAMMA(1/u)^-1? GAMMALN', 'FISHER', lambda u: (1 / u,), 1e300, 1.7e308)
case('TANH tiny', 'TANH', lambda u: (1 / u,), 1e300, 1.7e308)
case('ASINH tiny', 'ASINH', lambda u: (1 / u,), 1e300, 1.7e308)
case('ERF tiny', 'ERF', lambda u: (1 / u,), 1e300, 1.7e308)
case('ERF.PRECISE tiny', 'ERF.PRECISE', lambda u: (0.5 / u,), 1e300, 3.4e307)
case('BESSELJ(tiny, 1)', 'BESSELJ', lambda u: (1 / u, 1.0), 1e300, 1.7e308)
case('BESSELI(tiny, 2)', 'BESSELI', lambda u: (1 / u, 2.0), 1e100, 1e160)
case('SQRTPI? PMT', 'PMT', lambda u: (0.1, 10.0, 1 / u), 1e300, 1.7e308)
case('FV tiny pv', 'FV', lambda u: (-0.5, 100.0, 0.0, -1 / u), 1e250, 1.7e308)
case('NPV tiny', 'NPV', lambda u: (1.0, 1 / u), 1e300, 1.7e308)
case('SLN tiny', 'SLN', lambda u: (1 / u, 0.0, 10.0), 1e300, 1.7e308)
case('DDB tiny cost', 'DDB', lambda u: (1 / u, 0.0, 10.0, 1.0), 1e300, 1.7e308)
case('EFFECT? RRI', 'RRI', lambda u: (1.0, 1.0, 1.0 + 1 / u), 1e10, 1e20)
case('PDURATION tiny', 'IPMT', lambda u: (0.1, 1.0, 10.0, 1 / u), 1e300, 1.7e308)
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
json.dump(out, open('s5.json', 'w'))
