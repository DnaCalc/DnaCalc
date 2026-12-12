"""TOMS-708-style row-by-row rounding features on the 25 flat-top runs (feats3 base) -> feats10.json."""
import sys, json, struct
sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib')
import mpmath as mp
mp.mp.prec = 160
T = mp.mpf(2) ** 52
raw = json.load(open('raw.json')); R = json.load(open('feats3.json'))
def f(h): return mp.mpf(struct.unpack('>d', bytes.fromhex(h))[0])
def st(x): return mp.mpf(float(x))
def e(stored, exact): return float((stored - exact) * T)          # absolute error of a log-domain term, in 2^-52
def rl(stored, exact): return float((stored - exact) / exact * T)  # relative error of a factor
keep = ['lnbeta exact', 'num unstored', 'd1 exact', 'sno store', 'den store', 'norm store', 'r vs exact', 'q vs exact']
for r, F in zip(raw, R):
    g = r['g']; b = f(g['b']); nu = f(g['nu']); z = f(g['z']); lnx = f(g['lnx']); a = f(g['a'])
    lnu = st(mp.log(nu)); lz = st(mp.log(z)); L = st(mp.log(-lnx)); gl = st(mp.loggamma(b))
    G = {k: F['F'][k] for k in keep}
    G['b*RN(ln nu)'] = e(b * lnu, b * mp.log(nu))
    G['st(b*RN(ln nu))'] = e(st(b * lnu), b * mp.log(nu))
    G['b*RN(ln z)'] = e(b * lz, b * mp.log(z))
    G['st(b*RN(ln z))'] = e(st(b * lz), b * mp.log(z))
    G['st(b*L)'] = e(st(b * L), b * mp.log(-lnx))
    G['gl err'] = e(gl, mp.loggamma(b))
    G['Gamma(b) store'] = rl(st(mp.gamma(b)), mp.gamma(b))
    G['1/Gamma(b) store'] = rl(st(1 / mp.gamma(b)), 1 / mp.gamma(b))
    gam1 = 1 / mp.gamma(b + 1) - 1
    G['b(1+st gam1)'] = rl(b * (1 + st(gam1)), b * (1 + gam1))
    G['z^b store'] = rl(st(mp.exp(b * mp.log(z))), mp.exp(b * mp.log(z)))
    G['exp(st(b ln z)) '] = rl(mp.exp(st(b * lz)), mp.exp(b * mp.log(z)))
    G['nu^b store'] = rl(st(mp.exp(b * mp.log(nu))), mp.exp(b * mp.log(nu)))
    G['(-lnx)^b store'] = rl(st(mp.exp(b * mp.log(-lnx))), mp.exp(b * mp.log(-lnx)))
    G['exp(st(b L))'] = rl(mp.exp(st(b * L)), mp.exp(b * mp.log(-lnx)))
    G['st(lgam(a+b)) err'] = e(st(mp.loggamma(a + b)), mp.loggamma(a + b))
    G['st(b ln a)'] = e(st(b * st(mp.log(a))), b * mp.log(a))
    G['st(b ln(a+b))'] = e(st(b * st(mp.log(a + b))), b * mp.log(a + b))
    G['b+1 tie'] = F['F']['b+1 tie']
    F['F'] = G
json.dump(R, open('feats10.json', 'w')); print(len(R), list(R[0]['F']))
