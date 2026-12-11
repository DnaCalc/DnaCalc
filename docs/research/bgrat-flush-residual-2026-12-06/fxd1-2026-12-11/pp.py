"""Partial-product store features: every sub-product of E, N, 1/D, S, nu, nu, 1/z containing N, D or S."""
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
    E = D.ext(g['ez']); N = f(g['num']); Dn = D.ext(g['den']); S = D.ext(g['sno']); nu = f(g['nu']); z = f(g['z'])
    for e, n, d, s, k, zz in itertools.product((0, 1), (0, 1), (0, 1), (0, 1), (0, 1, 2), (0, 1)):
        if not (n or d or s): continue
        if e + n + d + s + k + zz < 2: continue
        P = (E if e else 1) * (N if n else 1) / (Dn if d else 1) * (S if s else 1) * nu ** k / (z if zz else 1)
        F['F']['pp %s%s%s%s%s%s' % ('E' if e else '', 'N' if n else '', '/D' if d else '', 'S' if s else '', 'n' * k, '/z' if zz else '')] = rel(P)
json.dump(R, open('feats4.json', 'w')); print(len(R[0]['F']))
