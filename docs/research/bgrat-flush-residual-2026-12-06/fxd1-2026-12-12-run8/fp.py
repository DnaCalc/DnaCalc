"""Store fingerprint: residual variance = s0^2 + c * g^2/(12 m_V^2); a binary64 store of V the model lacks gives c ~ 1."""
import sys, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
import numpy as np
from scipy.optimize import minimize
from scipy.stats import norm as N
from hyp import L
from sig import sigma
lo, hi, rel, idx = sigma(lambda d: d['corr_new'], 'rust new base', ret=True)
rows = [L[i] for i in idx]
sc = rel * 2.0 ** 52          # residual in units of 2^-52 relative = r * rel * 2^52
LO, HI = lo * sc, hi * sc
LO = np.where(lo <= -50, -np.inf, LO); HI = np.where(hi >= 50, np.inf, HI)
f = lambda k: np.array([float(d[k]) for d in rows])
a, b, x, nu, z, lnx, lnB, lnnu, lp = f('a'), f('b'), f('x'), f('nu'), f('z'), f('lnx'), f('lnbeta'), f('lnnu'), f('logpower')
T = -lnx; sno = f('sno_x'); d1 = f('d1_x'); qq = f('q'); corr = f('corr_x')
from scipy.special import gammaln, gamma
def mant(v):
    v = np.abs(v); return v / 2.0 ** np.floor(np.log2(v))
def ulpexp(v):  # 2^floor(log2|v|): absolute store error half-width 0.5*2^e*2^-52 -> in units of 2^-52: 0.5*2^e
    return 2.0 ** np.floor(np.log2(np.abs(v)))
ez = np.exp(-z); B = np.exp(lnB); P = np.exp(-z - lnnu - lnB + lp)
cand = {}
def rel_store(name, V, g=1.0): cand[name] = (g / mant(V)) ** 2 / 12
def abs_store(name, E, g=1.0): cand[name] = (g * ulpexp(E)) ** 2 / 12
for nm, V in {'e^-z': ez, 'T^b': T ** b, 'T^(b+1)': T ** (b + 1), 'B': B, 'Gamma(b)': gamma(b), 'z^b': z ** b, 'nu^b': nu ** b,
              'z^(b+1)': z ** (b + 1), 'nu^(b+1)': nu ** (b + 1), 'e^-z z^b': ez * z ** b, 'r=e^-z z^b/G(b)': ez * z ** b / gamma(b),
              'u=e^-z T^b/B': ez * T ** b / B, 'P=e^-z T^(b+1)/(nu B)': P, 'e^-z/(nu B)': ez / (nu * B), 'e^-z/nu': ez / nu, 'e^-z/B': ez / B,
              'nu B': nu * B, 'd1': d1, 'b-1': b - 1, 'b/6': b / 6, 'z+b+1': z + b + 1, '(z+b+1)/z': (z + b + 1) / z, '(z+b+1)/(4z)': (z + b + 1) / (4 * z),
              'nu^2': nu ** 2, '1/(4nu^2)': 0.25 / nu ** 2, 'j1=(z+b+1)/(4nu^2)': (z + b + 1) / (4 * nu ** 2), 'd1 j1': d1 * (z + b + 1) / (4 * nu ** 2),
              's_no': sno, 's_no nu': sno * nu, 's_no nu^2': sno * nu * nu, 'scaled=s_no nu^2/z': sno * nu * nu / z, 'nu^2/z': nu * nu / z, 'nu/z': nu / z,
              '1/z': 1 / z, 'P*d1': P * d1, 'P*s_no': P * sno, 'P*s_no*nu': P * sno * nu, 'corr/T': corr / T, 'u*d1': ez * T ** b / B * d1,
              'T': T, 'T^2': T * T, 'T^2/4': T * T / 4, '1/T': 1 / T, 'z/T': z / T, 'b+1': b + 1, 'z+b': z + b, 'b(b+1)': b * (b + 1),
              'q': qq, 'corr/q': corr / qq, 'q+corr': qq + corr, 'x^a': x ** a, 'x^nu': x ** nu, 'G(a+b)/G(a)': np.exp(gammaln(a + b) - gammaln(a)),
              '1/Gamma(b+1)': 1 / gamma(b + 1), 'e^-z T^(b+1)': ez * T ** (b + 1), 'T^(b+1)/nu': T ** (b + 1) / nu, 'T^(b+1)nu/z': T ** (b + 1) * nu / z,
              'e^-z/(nu B) * scaled': ez / (nu * B) * sno * nu * nu / z, 'T^(b+1) * scaled': T ** (b + 1) * sno * nu * nu / z}.items():
    rel_store(nm, V)
for nm, E in {'lp=(b+1)lnT': lp, 'lnT': np.log(T), 'b lnT': b * np.log(T), 'b ln z': b * np.log(z), 'b ln nu': b * np.log(nu), '-z-lnnu': -z - lnnu,
              '-z-lnnu-lnB': -z - lnnu - lnB, 'lnB': lnB, 'lnnu': lnnu, 'z': z, '-z-lnnu-lnB+lp': -z - lnnu - lnB + lp, '-z+lp': -z + lp, '-z-lnB': -z - lnB,
              'a lnx': a * lnx, 'ln G(b)': gammaln(b)}.items():
    abs_store(nm, E)
rng = np.random.default_rng(1)
rel_store('CONTROL random mantissa', 2 ** rng.random(len(rows)))
def nll(p, X):
    s2 = np.exp(2 * p[0]) + (X @ p[1:] if X is not None else 0)
    s = np.sqrt(np.maximum(s2, 1e-6)); m = 0.0
    pr = N.cdf((HI - m) / s) - N.cdf((LO - m) / s)
    return -np.sum(np.log(np.maximum(pr, 1e-300)))
r0 = minimize(lambda p: nll(p, None), [math.log(0.4)], method='L-BFGS-B'); print('base: nll %.1f s0 %.3f' % (r0.fun, math.exp(r0.x[0])))
res = []
for nm, v in cand.items():
    X = v[:, None]
    r = minimize(lambda p: nll(p, X), [math.log(0.3), 0.5], method='L-BFGS-B', bounds=[(-5, 2), (-3, 10)])
    res.append((r0.fun - r.fun, r.x[1], math.exp(r.x[0]), nm))
for t in sorted(res, reverse=True): print('  dLL %7.2f  c %+6.2f  s0 %.3f  %s' % t)
