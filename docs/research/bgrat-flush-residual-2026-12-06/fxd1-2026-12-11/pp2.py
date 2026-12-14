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
    E = D.ext(g['ez']); N = f(g['num']); Dn = D.ext(g['den']); nu = f(g['nu']); z = f(g['z']); b = f(g['b'])
    d1 = D.ext(g['d1']); j1 = (z + b + 1) * Fr(1, 4) / (nu * nu); S = d1 * j1
    for e, n, d, k, zz in itertools.product((0, 1), (0, 1), (0, 1), (0, 1, 2), (0, 1)):
        P = (E if e else 1) * (N if n else 1) / (Dn if d else 1) * S * nu ** k / (z if zz else 1)
        F['F']['p1 %s%s%sT%s%s' % ('E' if e else '', 'N' if n else '', '/D' if d else '', 'n' * k, '/z' if zz else '')] = rel(P)
json.dump(R, open('feats5.json', 'w')); print(len(R[0]['F']))
