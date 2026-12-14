import pickle, struct
exec(open('/tmp/fxd1_rep4.py').read().split('def sim(')[0])
def sim(r, crit, stop):
    best = None; be = None; prev = None
    for k, t in enumerate(r['tr']):
        it, x, df, corr, _, cdf, trials = t
        if prev is not None and stop(r, prev, t): return hx(best)
        e = abs(df) if crit == 'df' else abs(corr)
        if be is None or e < be: be = e; best = x
        prev = t
    return hx(best)
def ev(rows, crit, stop):
    valid = [r for r in rows if sim(r, 'df', lambda *a: False) == r['mine']]
    got = [sim(r, crit, stop) == r['exp'] for r in valid]
    gain = sum(1 for r, g in zip(valid, got) if g and r['mine'] != r['exp']); loss = sum(1 for r, g in zip(valid, got) if not g and r['mine'] == r['exp'])
    return len(valid), sum(got), gain, loss
no = lambda r, p, t: False
for crit in ('df', 'corr'):
    for name, stop in (('no stop', no), ('repeat stop p<1e-253', lambda r, p, t: t[5] == p[5] and fh(r['args'][0]) < 1e-253)):
        print(crit, name, 'bank', ev(A, crit, stop), 'fxo2', ev(B, crit, stop))
