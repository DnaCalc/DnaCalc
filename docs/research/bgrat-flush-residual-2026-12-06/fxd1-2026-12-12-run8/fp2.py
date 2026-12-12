import sys, math; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
exec(open('/home/koderbot/codex-runs/fxd1/w12/fp.py').read().split("r0 = minimize")[0])
def binsd(name, V, nb=6):
    m = mant(V); e = np.linspace(1, 2, nb + 1); out = []
    for lo_, hi_ in zip(e, e[1:]):
        k = (m >= lo_) & (m < hi_)
        r = minimize(lambda p: -np.sum(np.log(np.maximum(N.cdf((HI[k]) / math.exp(p[0])) - N.cdf((LO[k]) / math.exp(p[0])), 1e-300))), [math.log(0.4)])
        out.append('%.2f:%.3f(n%d)' % ((lo_ + hi_) / 2, math.exp(r.x[0]), k.sum()))
    print('%-28s' % name, ' '.join(out))
num = np.exp(lp); scaled = sno * nu * nu / z
binsd('T^(b+1)*scaled', num * scaled)
binsd('scaled', scaled)
binsd('num', num)
binsd('(z+b+1)/z', (z + b + 1) / z)
binsd('z+b', z + b)
binsd('b/6', b / 6)
binsd('corr', corr)
binsd('CONTROL', 2 ** rng.random(len(rows)))
