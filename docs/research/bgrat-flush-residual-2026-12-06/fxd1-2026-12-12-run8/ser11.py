import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
import series as SR
from series import D, st, score, LD
nu, z, num, T1 = D['nu'], D['z'], D['num'], D['T1']
nn_st = st(nu * nu)
def run(S, scale, label):
    s = SR.series(2.0 ** -52, dict(S, bp1=st))
    print('%6d  %s' % (score(T1 * st(num * (s * scale / z))), label))
run({}, nu * nu, 'model (A+bp1)')
run({'nn': st}, nn_st, 'nn stored, used in v and scale')
run({'nn': st, 'v': st}, nn_st, 'nn stored, v stored, scale nn_st')
run({'v': st}, nu * nu, 'v stored (from ext nn), scale ext')
run({'vform': lambda nu_, z_, lnx_: st(LD(0.25) / nn_st)}, nn_st, 'v = st(.25/nn_st), scale nn_st')
r = st(LD(1) / nu); vv = LD(0.25) * r * r
run({'vform': lambda *a: vv}, LD(1) / (r * r), 'v = .25*(1/nu)^2 with st(1/nu), scale 1/r^2')
run({'vform': lambda *a: st(vv)}, LD(1) / (r * r), '  same, v stored')
run({'vform': lambda *a: st(LD(0.25) * st(r * r))}, LD(1) / st(r * r), 'v = .25 st(r*r), scale 1/st(r*r)')
# scale as 1/(4 v z) with the series' own v
for vst in (False, True):
    vf = st(LD(0.25) / (nu * nu)) if vst else LD(0.25) / (nu * nu)
    s = SR.series(2.0 ** -52, {'bp1': st, 'vform': lambda *a, vf=vf: vf})
    print('%6d  scale 0.25/(v z), v stored=%s' % (score(T1 * st(num * (s * LD(0.25) / (vf * z)))), vst))
