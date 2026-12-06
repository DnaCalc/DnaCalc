"""Flat-top runs: per-row view. For rows near zero margin, Excel's side bounds the per-row offset; correlate it with the
model's own per-row rounding residuals (in units of 2^-52 of the correction)."""
import sys, json, struct
sys.path.insert(0, "/home/koderbot/codex-runs/fbl5/pylib"); sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/w')
import mpmath as mp
from d2 import run_dbg, ext, U, THR
mp.mp.prec = 300
def fd(hx): return struct.unpack('>d', bytes.fromhex(hx))[0]
def mpq(fr): return mp.mpf(fr.numerator) / mp.mpf(fr.denominator)
T = mp.mpf(2) ** 52
allrows = []
for fn in sys.argv[1:]:
    d = json.load(open(fn)); out, dbg = run_dbg(d['rows']); W = 2 * d['K'] + 1
    for r in range(len(d['rows']) // W):
        for g, x in zip(dbg[r * W:(r + 1) * W], d['xl'][r * W:(r + 1) * W]):
            m = float((abs(ext(g['corr'])) - THR) / U)
            a, b, nu, lnx, z, lp, lb, lnnu, lnb, pw = (mp.mpf(fd(g[k])) for k in ('a', 'b', 'nu', 'lnx', 'z', 'logpower', 'lnbase', 'lnnu', 'lnbeta', 'power'))
            cn = mp.mpf(float(mp.mpf(1) / 6))
            bcn = mp.mpf(float(b * cn)); d1m = mp.mpf(float(bcn - cn)); d1x = (b - 1) / 6
            f = {
              'd1 model - exact': float((d1m - d1x) / d1x * T),
              'st(b*cn) residual': float((bcn - b * cn) / abs(d1x) * T),
              'cn residual*(b-1)': float(((cn - mp.mpf(1) / 6) * (b - 1)) / d1x * T),
              'logpower residual': float((lp - pw * lb) * T),
              'lnbase residual*(b+1)': float((lb - mp.log(-lnx)) * (b + 1) * T),
              'lnbeta - exact': float(-(lnb - mp.log(mp.beta(a, b))) * T),
              'lnnu residual': float(-(lnnu - mp.log(nu)) * T),
              'num residual': float((mp.mpf(fd(g['num'])) - mp.exp(lp)) / mp.exp(lp) * T),
            }
            allrows.append((fn, r, m, x == '0000000000000000', f))
import statistics
names = list(allrows[0][4])
# For each run fit the best constant offset by minimising violations, then look at violating rows
runs = sorted({(fn, r) for fn, r, *_ in allrows})
print('feature means on rows where Excel is ZERO though the model margin is positive (model too high) / NONZERO though negative (model too low):')
hi = [f for fn, r, m, z, f in allrows if z and m > 0.15]; lo = [f for fn, r, m, z, f in allrows if (not z) and m < -0.15]
allf = [f for *_, f in allrows]
print('rows: model too high %d, model too low %d, all %d' % (len(hi), len(lo), len(allf)))
for n in names:
    print('  %-26s too high %+7.3f   too low %+7.3f   all rows %+7.3f (sd %.3f)' % (n, statistics.mean(f[n] for f in hi) if hi else 0, statistics.mean(f[n] for f in lo) if lo else 0, statistics.mean(f[n] for f in allf), statistics.pstdev(f[n] for f in allf)))
