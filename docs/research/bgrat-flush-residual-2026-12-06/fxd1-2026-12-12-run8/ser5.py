import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w12')
import numpy as np
from series import series, D, st, score, LD
s = series(2.0 ** -52, {'bp1': st})
nu, z, T, num, T1 = D['nu'], D['z'], -D['lnx'], D['num'], D['T1']
lp = D['logpower']
from ld import fr2ld
forms = {
 'A: num*s*nu*nu/z': num * (s * nu * nu / z),
 'num*s*nu/T': num * (s * nu / T),
 'num*(s*nu)/T': num * ((s * nu) / T),
 'num*s*z/(T*T)': num * (s * z / (T * T)),
 'num*s*nu*(nu/z)': num * (s * (nu * (nu / z))),
 'num/T*s*nu': (num / T) * s * nu,
 'num*s*nu^2/z with z=nu*T ext': num * (s * nu * nu / (nu * T)),
}
for k, P in forms.items():
    print('%6d  %s' % (score(T1 * st(P)), k))
# unstored power variants under A
SS = s * nu * nu / z
import mpmath
