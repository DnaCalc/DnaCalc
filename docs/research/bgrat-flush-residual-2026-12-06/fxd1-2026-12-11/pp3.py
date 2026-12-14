"""Partial-product store features with the sum seeded by J0 = q/r (TOMS 708), corrections only."""
import sys, json, struct, itertools
sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib'); sys.path.insert(0, '.')
from fractions import Fraction as Fr
import dbg as D
T = Fr(2) ** 52
raw = json.load(open('raw.json')); R = json.load(open('feats3.json'))
def f(h): return Fr(struct.unpack('>d', bytes.fromhex(h))[0])
def rel(x): return float((Fr(float(x)) - x) / x * T)
for r, F in zip(raw, R):
    g = r['g']
    E = D.ext(g['ez']); N = f(g['num']); Dn = D.ext(g['den']); nu = f(g['nu']); z = f(g['z']); b = f(g['b']); lnx = f(g['lnx'])
    q = f(g['q']); rr = f(g['r']); S0 = D.ext(g['sno'])
    ds = [D.ext(g['d1']), D.ext(g['d2']), D.ext(g['d3'])]
    for jname, j0 in (('J0x', q / rr), ('J0s', Fr(float(q / rr)))):
        v = Fr(1, 4) / (nu * nu); t2 = Fr(1, 4) * lnx * lnx; j = j0; t = Fr(1); n2 = 0; S = Fr(0)
        for k in range(3):
            bp = b + n2; j = (bp * (bp + 1) * j + (z + bp + 1) * t) * v; n2 += 2; t = t * t2; S += ds[k] * j
        for e, n, d, kk, zz in itertools.product((0, 1), (0, 1), (0, 1), (0, 1, 2), (0, 1)):
            P = (E if e else 1) * (N if n else 1) / (Dn if d else 1) * S * nu ** kk / (z if zz else 1)
            F['F']['%s %s%s%sS%s%s' % (jname, 'E' if e else '', 'N' if n else '', '/D' if d else '', 'n' * kk, '/z' if zz else '')] = rel(P)
        F['F'][jname + ' smooth'] = float((S - S0) / S0 * T)
json.dump(R, open('feats6.json', 'w')); print(len(R[0]['F']))
