"""Score candidate corrections on the finite-regime tie rows (/tmp/leaves.json)."""
import sys, json, struct, math
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7'); sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib')
from fractions import Fraction as Fr
from rnd import rn53, rn64
import mpmath as mp
mp.mp.prec = 160
import eng
def fh(h): return struct.unpack('>d', bytes.fromhex(h[-16:]))[0]
def F(x): return Fr(x)
def m2f(v):
    v = mp.mpf(v)
    if v == 0: return Fr(0)
    sg, m, e, bc = v._mpf_
    return (-1 if sg else 1) * Fr(int(m)) * (Fr(2) ** int(e))
def f2m(v): return mp.mpf(v.numerator) / v.denominator
def EXP(v): return m2f(mp.exp(f2m(v)))
def LN(v): return m2f(mp.log(f2m(v)))
R = json.load(open('/tmp/leaves.json'))
L = []
for r in R:
    g = r['g']; d = {}
    for k in ('a', 'b', 'nu', 'lnx', 'z', 'power', 'lnbase', 'logpower', 'lnnu', 'lnbeta', 'num', 'q', 'r', 'w'):
        d[k] = Fr(fh(g[k]))
    if 'corr_new' in r: d['corr_new'] = eng.ext(r['corr_new'])
    for k in ('den', 'norm', 'ez', 'pref', 'sno', 'ssum', 'corr', 'd1', 'd2', 'd3', 'eg', 'u', 'summ'):
        d[k + '_x'] = eng.ext(g[k])
    for k in ('lb_gl', 'lb_sl', 'lb_sab', 'lb_ds', 'lb_ab', 'lb_h', 'lb_l05', 'lb_lab', 'lb_blab', 'lb_llh', 'lb_s'):
        if k in g: d[k] = Fr(fh(g[k]))
    d['x'] = Fr(fh(r['x'])); d['XL'] = Fr(fh(r['xl'])); d['q'] = Fr(fh(r['q']))
    L.append(d)
def score(fn, label, show=True):
    ok = 0; bad = []
    for i, d in enumerate(L):
        c = fn(d)
        cs = rn53(c)
        if rn53(rn64(d['q'] + cs)) == d['XL']: ok += 1
        else: bad.append(i)
    if show: print('%-60s %5d / %d' % (label, ok, len(L)), flush=True)
    return ok, bad
def model(d):
    den = rn64(EXP(rn64(d['lnnu'] + d['lnbeta'])))
    norm = rn64(d['num'] / den)
    ez = rn64(EXP(-d['z']))
    pref = rn64(ez * norm)
    ssum = rn64(rn64(rn64(d['sno_x'] * d['nu']) * d['nu']) / d['z'])
    return rn64(pref * ssum)
if __name__ == '__main__':
    same = sum(model(d) == d['corr_x'] for d in L); print('model recompute equals engine corr on', same, 'of', len(L))
    score(lambda d: d['corr_x'], 'engine corr')
    score(model, 'recomputed model')
