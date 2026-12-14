"""Round-toward-zero store features for every partial product and the stored leaves."""
import sys, json, struct, itertools, math
sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib'); sys.path.insert(0, '.')
from fractions import Fraction as Fr
import mpmath as mp
import dbg as D
mp.mp.prec = 200
T = Fr(2) ** 52
def rz(x):
    """truncate Fraction to binary64 toward zero (normal range)"""
    s = -1 if x < 0 else 1; x = abs(x)
    e = x.numerator.bit_length() - x.denominator.bit_length()
    if Fr(2) ** e > x: e -= 1
    if Fr(2) ** (e + 1) <= x: e += 1
    q = x / Fr(2) ** (e - 52); n = q.numerator // q.denominator
    return s * Fr(n) * Fr(2) ** (e - 52)
def relz(x): return float((rz(x) - x) / x * T)
raw = json.load(open('raw.json')); R = json.load(open('feats3.json'))
def f(h): return Fr(struct.unpack('>d', bytes.fromhex(h))[0])
for r, F in zip(raw, R):
    g = r['g']
    E = D.ext(g['ez']); N = f(g['num']); Dn = D.ext(g['den']); S = D.ext(g['sno']); nu = f(g['nu']); z = f(g['z'])
    lp = f(g['logpower'])
    Nx = Fr(mp.exp(mp.mpf(lp.numerator) / lp.denominator).man) * Fr(2) ** int(mp.exp(mp.mpf(lp.numerator) / lp.denominator).exp)
    F['F']['rz num'] = float((rz(Nx) - N) / N * T)
    for e, n, d, s, k, zz in itertools.product((0, 1), (0, 1), (0, 1), (0, 1), (0, 1, 2), (0, 1)):
        if not (n or d or s): continue
        if e + n + d + s + k + zz < 1: continue
        P = (E if e else Fr(1)) * (N if n else Fr(1)) / (Dn if d else Fr(1)) * (S if s else Fr(1)) * nu ** k / (z if zz else Fr(1))
        if d and not (e or n or s or k or zz): P = Dn
        F['F']['rz %s%s%s%s%s%s' % ('E' if e else '', 'N' if n else '', '/D' if d else '', 'S' if s else '', 'n' * k, '/z' if zz else '')] = relz(P)
json.dump(R, open('feats7.json', 'w')); print(len(R[0]['F']))
