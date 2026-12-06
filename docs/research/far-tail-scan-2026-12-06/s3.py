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
for df in (1.0, 2.0, 3.0, 10.0, 200.0):
    case('CHISQ.DIST pdf df=%g' % df, 'CHISQ.DIST', lambda u, df=df: (u, df, False), 10.0, 1e5)
    case('CHISQ.DIST.RT df=%g' % df, 'CHISQ.DIST.RT', lambda u, df=df: (u, df), 10.0, 1e5)
    case('CHISQ.DIST cdf small x df=%g' % df, 'CHISQ.DIST', lambda u, df=df: (1 / u, df, True), 1e2, 1e300)
for a in (0.5, 1.0, 2.0, 7.5, 100.0):
    case('GAMMA.DIST pdf a=%g' % a, 'GAMMA.DIST', lambda u, a=a: (u, a, 1.0, False), 10.0, 1e5)
    case('GAMMA.DIST cdf small x a=%g' % a, 'GAMMA.DIST', lambda u, a=a: (1 / u, a, 1.0, True), 1e2, 1e300)
for a in (2.0, 7.5):
    case('GAMMA.DIST pdf small x a=%g' % a, 'GAMMA.DIST', lambda u, a=a: (1 / u, a, 1.0, False), 1e2, 1e300)
for d1, d2 in ((1.0, 1.0), (2.0, 2.0), (2.0, 5.0), (5.0, 2.0), (10.0, 20.0)):
    case('F.DIST pdf large x (%g,%g)' % (d1, d2), 'F.DIST', lambda u, d1=d1, d2=d2: (u, d1, d2, False), 10.0, 1e300)
    case('F.DIST.RT (%g,%g)' % (d1, d2), 'F.DIST.RT', lambda u, d1=d1, d2=d2: (u, d1, d2), 10.0, 1e300)
    case('F.DIST cdf small x (%g,%g)' % (d1, d2), 'F.DIST', lambda u, d1=d1, d2=d2: (1 / u, d1, d2, True), 1e2, 1e300)
for d1, d2 in ((5.0, 2.0), (10.0, 20.0)):
    case('F.DIST pdf small x (%g,%g)' % (d1, d2), 'F.DIST', lambda u, d1=d1, d2=d2: (1 / u, d1, d2, False), 1e2, 1e300)
for a, b in ((2.0, 1.0), (5.0, 1.0), (5.5, 3.0), (2.0, 0.5)):
    case('BETA.DIST cdf small x (%g,%g)' % (a, b), 'BETA.DIST', lambda u, a=a, b=b: (1 / u, a, b, True), 1e2, 1e300)
    case('BETA.DIST pdf small x (%g,%g)' % (a, b), 'BETA.DIST', lambda u, a=a, b=b: (1 / u, a, b, False), 1e2, 1e300)
for k in (0.5, 1.0, 3.0):
    case('WEIBULL.DIST pdf k=%g' % k, 'WEIBULL.DIST', lambda u, k=k: (u, k, 1.0, False), 2.0, 1e7)
case('WEIBULL.DIST cdf small x k=3', 'WEIBULL.DIST', lambda u: (1 / u, 3.0, 1.0, True), 1e2, 1e300)
for k in (0.0, 1.0, 50.0):
    case('POISSON.DIST mass k=%g' % k, 'POISSON.DIST', lambda u, k=k: (k, u, False), 10.0, 1e4)
case('POISSON.DIST mass k=20 small mean', 'POISSON.DIST', lambda u: (20.0, 1 / u, False), 1e2, 1e300)
case('BINOM.DIST mass (10,20,p) small p', 'BINOM.DIST', lambda u: (10.0, 20.0, 1 / u, False), 1e2, 1e300)
case('BINOM.DIST mass (20,20,p) small p', 'BINOM.DIST', lambda u: (20.0, 20.0, 1 / u, False), 1e2, 1e300)
case('NEGBINOM.DIST mass (0,5,p)', 'NEGBINOM.DIST', lambda u: (0.0, 5.0, 1 / u, False), 1e2, 1e300)
case('NEGBINOM.DIST cdf (0,5,p)', 'NEGBINOM.DIST', lambda u: (0.0, 5.0, 1 / u, True), 1e2, 1e300)
case('LOGNORM.DIST pdf sd=0.5', 'LOGNORM.DIST', lambda u: (u, 0.0, 0.5, False), 10.0, 1e12)
case('LOGNORM.DIST cdf sd=0.5', 'LOGNORM.DIST', lambda u: (1 / u, 0.0, 0.5, True), 10.0, 1e12)
case('NORM.DIST pdf sd=1e-3', 'NORM.DIST', lambda u: (u, 0.0, 1e-3, False), 1e-3, 1.0)
case('CHIDIST df=3', 'CHIDIST', lambda u: (u, 3.0), 10.0, 1e5)
case('TDIST 2 tails df=4', 'TDIST', lambda u: (u, 4.0, 2.0), 10.0, 1e150)
case('FDIST (3,4)', 'FDIST', lambda u: (u, 3.0, 4.0), 10.0, 1e300)
case('GAMMADIST pdf a=2', 'GAMMADIST', lambda u: (u, 2.0, 1.0, False), 10.0, 1e5)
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
json.dump(out, open('s3.json', 'w'))
