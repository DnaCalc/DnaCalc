import sys, json, struct, time
sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib')
import mpmath as mp
mp.mp.prec = 120
raw = json.load(open('raw.json')); R = json.load(open('feats2.json'))
def f(h): return struct.unpack('>d', bytes.fromhex(h))[0]
T = mp.mpf(2) ** 52; t0 = time.time()
for i, (r, F) in enumerate(zip(raw, R)):
    g = r['g']; b = mp.mpf(f(g['b'])); z = mp.mpf(f(g['z'])); q = mp.mpf(f(g['q'])); rr = mp.mpf(f(g['r']))
    Q = mp.gammainc(b, z, mp.inf, regularized=True)
    F['F']['q vs exact'] = float((q - Q) / Q * T)
    rx = mp.exp(-z) * z ** b / mp.gamma(b)
    F['F']['r vs exact'] = float((rr - rx) / rx * T)
    if i == 50: print('eta', (time.time() - t0) / 51 * len(raw), flush=True)
del_keys = ['corr/ssum*d1']
for F in R:
    for k in del_keys: F['F'].pop(k, None)
json.dump(R, open('feats3.json', 'w'))
import statistics
print('q err units: sd', statistics.pstdev([F['F']['q vs exact'] for F in R]), 'r err sd', statistics.pstdev([F['F']['r vs exact'] for F in R]))
