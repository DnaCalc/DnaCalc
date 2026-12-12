import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w7')
from hyp import L, score
from x87 import *
score(lambda d: d['corr_new'], 'rust new base')
score(lambda d: mul(d['u_x'], d['sno_x']), 'u * s_no (TOMS prefactor r exp(g))')
score(lambda d: mul(mul(d['r'], d['eg_x']), d['sno_x']), 'r * eg * s_no')
score(lambda d: mul(st(d['u_x']), d['sno_x']), 'st(u) * s_no')
