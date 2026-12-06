"""Far-tail scan around DBL_MIN: where does the engine refuse or flush differently from Excel?"""
import ts, eng, json, random, math, subprocess, sys
from collections import Counter
NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new8.bin'
def run(fn, rows, binp=NEW):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
DBL_MIN = 2.2250738585072014e-308
def kind(h):
    if h.startswith('e:'): return 'err'
    if h.startswith('E:NotImpl'): return 'REFUSED'
    if h.startswith('E:'): return 'err'
    if len(h) != 16: return 'other'
    v = ts.f(h)
    return 'zero' if v == 0 else ('subnormal' if abs(v) < DBL_MIN else 'normal')
# (label, function, argument builder from scan value u, lo, hi, log scale?)
cases = [
 ('NORM.S.DIST cdf', 'NORM.S.DIST', lambda u: (u, True), -39.5, -36.0, False),
 ('NORM.S.DIST pdf', 'NORM.S.DIST', lambda u: (u, False), 36.0, 39.5, False),
 ('NORM.DIST cdf', 'NORM.DIST', lambda u: (u, 0.0, 1.0, True), -39.5, -36.0, False),
 ('NORM.DIST pdf sd=3', 'NORM.DIST', lambda u: (u, 0.0, 3.0, False), 108.0, 118.0, False),
 ('EXPON.DIST pdf', 'EXPON.DIST', lambda u: (u, 1.0, False), 700.0, 750.0, False),
 ('GAMMA.DIST pdf a=3', 'GAMMA.DIST', lambda u: (u, 3.0, 1.0, False), 700.0, 760.0, False),
 ('GAMMA.DIST cdf a=3 small x', 'GAMMA.DIST', lambda u: (u, 3.0, 1.0, True), 1e-110, 1e-98, True),
 ('GAMMA.DIST cdf a=0.5 small x', 'GAMMA.DIST', lambda u: (u, 0.5, 1.0, True), 1e-320, 1e-300, True),
 ('CHISQ.DIST.RT df=5', 'CHISQ.DIST.RT', lambda u: (u, 5.0), 1400.0, 1520.0, False),
 ('CHISQ.DIST cdf df=5 small x', 'CHISQ.DIST', lambda u: (u, 5.0, True), 1e-128, 1e-118, True),
 ('CHISQ.DIST pdf df=5', 'CHISQ.DIST', lambda u: (u, 5.0, False), 1400.0, 1520.0, False),
 ('WEIBULL.DIST pdf', 'WEIBULL.DIST', lambda u: (u, 2.0, 1.0, False), 26.0, 27.6, False),
 ('LOGNORM.DIST cdf', 'LOGNORM.DIST', lambda u: (u, 0.0, 1.0, True), 1e-17, 1e-15, True),
 ('LOGNORM.DIST pdf', 'LOGNORM.DIST', lambda u: (u, 0.0, 1.0, False), 1e15, 1e17, True),
 ('POISSON.DIST mass k=5', 'POISSON.DIST', lambda u: (5.0, u, False), 700.0, 780.0, False),
 ('POISSON.DIST cdf k=5', 'POISSON.DIST', lambda u: (5.0, u, True), 700.0, 780.0, False),
 ('BINOM.DIST mass (5,100,p)', 'BINOM.DIST', lambda u: (5.0, 100.0, u, False), 1e-66, 1e-60, True),
 ('BINOM.DIST cdf (95,100,p) upper', 'BINOM.DIST', lambda u: (4.0, 100.0, 1.0 - u, True), 1e-4, 1e-2, True),
 ('NEGBINOM.DIST mass (5,3,p)', 'NEGBINOM.DIST', lambda u: (5.0, 3.0, u, False), 1e-108, 1e-100, True),
 ('NEGBINOM.DIST cdf (5,3,p)', 'NEGBINOM.DIST', lambda u: (5.0, 3.0, u, True), 1e-108, 1e-100, True),
 ('T.DIST pdf df=5', 'T.DIST', lambda u: (u, 5.0, False), 1e50, 1e53, True),
 ('F.DIST pdf (x,4,6)', 'F.DIST', lambda u: (u, 4.0, 6.0, False), 1e74, 1e80, True),
 ('F.DIST cdf (x,4,6) small x', 'F.DIST', lambda u: (u, 4.0, 6.0, True), 1e-158, 1e-150, True),
 ('BETA.DIST cdf (x,5,3)', 'BETA.DIST', lambda u: (u, 5.0, 3.0, True), 1e-64, 1e-60, True),
 ('BETA.DIST pdf (x,5,3)', 'BETA.DIST', lambda u: (u, 5.0, 3.0, False), 1e-80, 1e-74, True),
 ('PHI', 'PHI', lambda u: (u,), 36.0, 39.5, False),
 ('ERFC', 'ERFC', lambda u: (u,), 26.0, 27.6, False),
 ('ERFC.PRECISE', 'ERFC.PRECISE', lambda u: (u,), 26.0, 27.6, False),
 ('EXP', 'EXP', lambda u: (u,), -746.0, -707.0, False),
 ('POWER 0.5^u', 'POWER', lambda u: (0.5, u), 1020.0, 1078.0, False),
]
random.seed(8)
out = {}
for label, fn, build, lo, hi, logscale in cases:
    us = [math.exp(random.uniform(math.log(lo), math.log(hi))) if logscale else random.uniform(lo, hi) for i in range(80)]
    rows = [build(u) for u in us]
    try:
        xl = ts.ask(fn, rows)
    except Exception as err:
        print('%-34s ASK FAILED %s' % (label, str(err)[:80])); continue
    en = run(fn, rows)
    tab = Counter((kind(x), kind(e)) for e, x in zip(en, xl))
    flag = any(a != b for (a, b) in tab) 
    print('%-34s %s %s' % (label, '<<<' if flag else '   ', ' '.join('%s/%s:%d' % (a, b, n) for (a, b), n in sorted(tab.items()))))
    out[label] = {'fn': fn, 'rows': [[eng.h(v) if not isinstance(v, bool) else v for v in r] for r in rows], 'xl': xl, 'eng': en}
json.dump(out, open('s1.json', 'w'))
