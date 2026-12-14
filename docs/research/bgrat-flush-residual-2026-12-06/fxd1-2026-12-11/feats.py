"""Compute per-row margins and candidate rounding features for the flat-top runs; cache to feats.json."""
import sys, json, struct
sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib'); sys.path.insert(0, '.')
import mpmath as mp
from fractions import Fraction as Fr
import dbg as D
mp.mp.prec = 200
U = Fr(2) ** -1074; THR = Fr(2) ** -1022 - U / 2; T = mp.mpf(2) ** 52
def q(fr): return mp.mpf(fr.numerator) / mp.mpf(fr.denominator)
def st(x): return mp.mpf(float(x))  # binary64 round (normal range)
def rel(stored, exact): return float((stored - exact) / exact * T)
rows_all = []
for fn in ['f2.json', 'f4.json', 'f5.json']:
    d = json.load(open('/home/koderbot/codex-runs/fbl5/w/' + fn)); W = 2 * d['K'] + 1
    out, recs = D.run(d['rows'])
    for r in range(len(d['rows']) // W):
        for k in range(W):
            i = r * W + k; g = recs[i]
            rows_all.append({'run': fn + ':%d' % r, 'xl': d['xl'][i], 'g': g, 'out': out[i]})
print('rows', len(rows_all))
res = []
for n, R in enumerate(rows_all):
    g = R['g']
    a, b, nu, lnx, z, pw, lb, lp, lnnu, lnbeta, num, qq, rr = (q(D.dbl(g[k])) for k in ('a', 'b', 'nu', 'lnx', 'z', 'power', 'lnbase', 'logpower', 'lnnu', 'lnbeta', 'num', 'q', 'r'))
    den, norm, ez, pref, sno, ssum, corr, eg, u, d1, d2, summ = (q(D.ext(g[k])) for k in ('den', 'norm', 'ez', 'pref', 'sno', 'ssum', 'corr', 'eg', 'u', 'd1', 'd2', 'summ'))
    m = float((abs(D.ext(g['corr'])) - THR) / U)
    j1 = (z + b + 1) * mp.mpf(0.25) / (nu * nu)
    F = {}
    F['num unstored'] = rel(mp.exp(lp), num) * -1 if False else float((mp.exp(lp) - num) / num * T)
    F['lp unstored'] = float((pw * lb - lp) * T)
    F['power unstored'] = float(((b + 1) - pw) * lb * T)
    F['lnbeta exact'] = float(-(mp.log(mp.beta(a, b)) - lnbeta) * T)
    F['den store'] = -rel(st(den), den)
    F['norm store'] = rel(st(norm), norm)
    F['pref store'] = rel(st(pref), pref)
    F['sno store'] = rel(st(sno), sno)
    F['ssum store'] = rel(st(ssum), ssum)
    d1x = (b - 1) / 6
    F['d1 exact'] = float((d1x - d1) / d1 * T)
    F['j1 store'] = rel(st(j1), j1)
    F['zb1 store'] = rel(st(z + b + 1), z + b + 1)
    F['d1j1 store'] = rel(st(d1 * j1), d1 * j1)
    F['1/den store'] = rel(st(1 / den), 1 / den)
    F['ez*num store'] = rel(st(ez * num), ez * num)
    F['num/den*ssum store'] = rel(st(norm * ssum), norm * ssum)
    e1 = lp - lnnu - lnbeta
    F['st(lp-lnnu-lnbeta)'] = float((st(lp - lnnu - lnbeta) - e1) * T)
    F['st(lp-lnbeta)'] = float((st(st(lp - lnbeta) - lnnu) - e1) * T)
    F['st(lp-lnnu)'] = float((st(st(lp - lnnu) - lnbeta) - e1) * T)
    F['exp(-lnbeta) store'] = rel(st(mp.exp(-lnbeta)), mp.exp(-lnbeta))
    F['exp(lnbeta) store'] = -rel(st(mp.exp(lnbeta)), mp.exp(lnbeta))
    F['B exact store'] = -rel(st(mp.beta(a, b)), mp.beta(a, b))
    F['q vs exact'] = 0.0
    F['b+1 tie'] = float(pw - (b + 1)) * 2.0 ** 53
    F['corr/ssum*d1'] = 0.0
    res.append({'run': R['run'], 'xl': R['xl'], 'm': m, 'F': F, 'b': g['b'], 'out': R['out']})
    if n % 2000 == 0: print(n, flush=True)
json.dump(res, open('feats.json', 'w'))
