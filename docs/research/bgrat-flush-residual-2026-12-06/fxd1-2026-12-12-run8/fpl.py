"""Store fingerprint on long-double programs: residual var = s0^2 + c/(12 m_V^2) (relative stores) or c*(2^e_E)^2/12 (exponent stores)."""
import sys, math, pickle; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from scipy.optimize import minimize
from scipy.stats import norm as N
from scipy.special import gammaln, gamma
from ld import D, LD, st, score
LOa, HIa = pickle.load(open('/tmp/fxd1_iv.pkl', 'rb'))
ok = ~np.isnan(LOa)
def resid(c0):
    c0 = c0[ok]; ac = np.abs(c0)
    lo = ((LOa[ok] - c0) / ac * LD(2.0 ** 52)).astype(np.float64)
    hi = ((HIa[ok] - c0) / ac * LD(2.0 ** 52)).astype(np.float64)
    return lo, hi
def nll(p, lo, hi, X):
    s2 = np.exp(2 * p[0]) + (X @ p[1:] if X is not None else 0)
    s = np.sqrt(np.maximum(s2, 1e-6))
    pr = N.cdf(hi / s) - N.cdf(lo / s)
    return -np.sum(np.log(np.maximum(pr, 1e-300)))
f = lambda k: D[k][ok].astype(np.float64)
a, b, x, nu, z, lnx, lnB, lnnu, lp, sno, qq = (f(k) for k in ('a', 'b', 'x', 'nu', 'z', 'lnx', 'lnbeta', 'lnnu', 'logpower', 'sno_x', 'q'))
T = -lnx; d1 = f('d1_x')
def mant(v): v = np.abs(v); return v / 2.0 ** np.floor(np.log2(v))
def ue(v): return 2.0 ** np.floor(np.log2(np.abs(v)))
ez = np.exp(-z); B = np.exp(lnB); num = np.exp(lp); SS = sno * nu * nu / z
def candidates(extra=None):
    C = {}
    rel = {'e^-z': ez, 'T^b': T ** b, 'num': num, 'B': B, 'Gamma(b)': gamma(b), 'z^b': z ** b, 'nu^b': nu ** b, 'norm=e^-z/(nu B)': ez / (nu * B),
           'd1': d1, 'b/6': b / 6, 'z+b+1': z + b + 1, '(z+b+1)/z': (z + b + 1) / z, 'nu^2': nu ** 2, '1/(4nu^2)': 0.25 / nu ** 2,
           'j1': (z + b + 1) / (4 * nu ** 2), 'd1 j1': d1 * (z + b + 1) / (4 * nu ** 2), 's_no': sno, 's_no nu': sno * nu, 's_no nu^2': sno * nu * nu,
           'SS': SS, 'nu^2/z': nu * nu / z, 'nu/z': nu / z, '1/z': 1 / z, 'num*SS': num * SS, 'num*s_no': num * sno, 'num*s_no*nu': num * sno * nu,
           'num*s_no*nu^2': num * sno * nu * nu, 'norm*num': ez / (nu * B) * num, 'corr': ez / (nu * B) * num * SS, 'q': qq, 'T': T, 'T^2/4': T * T / 4,
           'z+b': z + b, 'b+1': b + 1, 'b(b+1)': b * (b + 1), 'd1*(z+b+1)': d1 * (z + b + 1), '(z+b+1)*v*nu^2': (z + b + 1) / 4,
           'num/z': num / z, 'num*nu': num * nu, 'num*nu^2': num * nu * nu, 'num*nu^2/z': num * nu * nu / z, 'num*d1': num * d1, 'num*T1-ish': num * ez / (nu * B)}
    for k, v in rel.items(): C['rel ' + k] = 1 / (12 * mant(v) ** 2)
    ab = {'lp': lp, 'lnT': np.log(T), 'b lnT': b * np.log(T), 'b ln z': b * np.log(z), 'lnB': lnB, 'lnnu': lnnu, 'ln G(b)': gammaln(b), '-z-lnnu': -z - lnnu,
          '-z-lnnu-lnB': -z - lnnu - lnB}
    for k, v in ab.items(): C['abs ' + k] = ue(v) ** 2 / 12
    # sum stores whose absolute error enters relative to the leading term (z+b+1): stores of b+1, z+b
    C['sum b+1 /(z+b+1)'] = (ue(b + 1) / (z + b + 1)) ** 2 / 12
    C['sum z+b /(z+b+1)'] = (ue(z + b) / (z + b + 1)) ** 2 / 12
    C['sum b/6 via d1 (b/(1-b))'] = (ue(b / 6) / np.abs(d1)) ** 2 / 12
    rng = np.random.default_rng(7); C['CONTROL'] = 1 / (12 * (2 ** rng.random(len(b))) ** 2)
    if extra: C.update(extra)
    return C
def fingerprint(c0, label, top=25, extra=None):
    lo, hi = resid(c0)
    r0 = minimize(lambda p: nll(p, lo, hi, None), [math.log(0.4)], method='L-BFGS-B')
    print('%s: score %d nll %.1f s0 %.3f' % (label, score(c0), r0.fun, math.exp(r0.x[0])))
    res = []
    for nm, v in candidates(extra).items():
        X = v[:, None]
        r = minimize(lambda p: nll(p, lo, hi, X), [math.log(0.3), 0.5], method='L-BFGS-B', bounds=[(-5, 2), (-3, 30)])
        res.append((r0.fun - r.fun, r.x[1], math.exp(r.x[0]), nm))
    res.sort(reverse=True)
    for t in res[:top]: print('  dLL %7.2f  c %+6.2f  s0 %.3f  %s' % t)
    return res
if __name__ == '__main__':
    from series import series
    s = series(2.0 ** -52, {'bp1': st})
    SSl = s * D['nu'] * D['nu'] / D['z']
    fingerprint(D['T1'] * D['num'] * SSl, 'M+bp1')
    fingerprint(D['T1'] * st(D['num'] * SSl), 'A+bp1')
