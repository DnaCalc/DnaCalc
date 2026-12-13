import sys, pickle, math, struct, random
sys.argv = ['nsim.py', 'x']
exec(open('/home/koderbot/codex-runs/fxd1/w14/nsim.py').read().split("if __name__ == '__main__':")[0])
def newton_k(p, a, b, x0, K, dk, what):
    exponent = max(-13.0 - 5.0 / (a * a) - p ** -0.2, -150.0)
    tol = min(10.0 ** exponent, 2.220446049250313e-16)
    x = x0; iters = 0; last_corr = 0.0; last_adj = 1.0; step_limit = math.inf; best = x; be = math.inf; trials = 0; k = 0
    while True:
        cdf = bd(x, a, b, True); dens = bd(x, a, b, False)
        if k == K:
            if what == 'dens': dens = nudge(dens, dk)
            else: cdf = nudge(cdf, dk)
        k += 1
        if b != 1.0: cdf = flush(cdf)
        df = flush(cdf - p); e = abs(df)
        if e < be: be = e; best = x
        if iters >= 500: return best if be <= 1e-12 * p else 'error:Num'
        if e == 0: return best
        corr = df / dens
        if not math.isfinite(corr) or abs(corr) <= tol: return best
        if last_corr != 0 and corr * last_corr <= 0: step_limit = max(abs(last_adj), 1e-300)
        last_corr = corr; factor = 1.0
        while True:
            trials += 1
            if trials >= 700: return best if be <= 1e-12 * p else 'error:Num'
            scaled = flush(factor * df)
            if scaled == 0: return best
            last_adj = scaled / dens
            nxt = x - last_adj
            if abs(last_adj) < step_limit and 0 < nxt < 1:
                if nxt == x:
                    return best if (factor == 1.0 or b == 1.0 or x >= 1 - 2.220446049250313e-16 or be <= 1e-3 * p) else 'error:Num'
                x = nxt; iters += 1; break
            factor = factor / 3.0
R = pickle.load(open('/tmp/fxd1_rep2.pkl', 'rb'))
for r in R:
    if r['mine'] == r['exp'] or not r['tr']: continue
    p, a, b = [fh(v) for v in r['args']]
    x0 = r['tr'][0][1]; n = len(r['tr'])
    hits = []
    for what in ('dens', 'cdf'):
        for K in range(n):
            for dk in (-1, 1):
                g = newton_k(p, a, b, x0, K, dk, what)
                if (hx(g) if isinstance(g, float) else g) == r['exp']: hits.append((what, K, dk))
    print('p %.3g a %.4g b %.4g n %d  single nudges giving Excel: %d  %s' % (p, a, b, n, len(hits), hits[:12]))
