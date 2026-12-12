import sys, json, struct
sys.path.insert(0, '.')
from fractions import Fraction as Fr
import dbg as D
T = Fr(2) ** 52
raw = json.load(open('raw.json')); R = json.load(open('feats3.json'))
def f(h): return Fr(struct.unpack('>d', bytes.fromhex(h))[0])
def rel(x): return float((Fr(float(x)) - x) / x * T)
keep = ['q vs exact', 'r vs exact', 'num unstored', 'd1 exact', 'lnbeta exact', 'ssum store', 'sno store', 'pref store', 'norm store', 'den store']
for w, F in zip(raw, R):
    g = w['g']; q = f(g['q']); r = f(g['r']); corr = D.ext(g['corr']); E = D.ext(g['ez'])
    F['F'] = {k: F['F'][k] for k in keep}
    F['F']['rho=corr/q store'] = rel(corr / q); F['F']['corr/r store'] = rel(corr / r); F['F']['corr/E store'] = rel(corr / E)
    F['F']['corr/(qE) store'] = rel(corr / (q * E)); F['F']['q/r store'] = rel(q / r); F['F']['q/E store'] = rel(q / E)
json.dump(R, open('feats8.json', 'w'))
