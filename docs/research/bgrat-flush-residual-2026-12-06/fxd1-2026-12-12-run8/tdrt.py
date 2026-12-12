import sys; sys.path.insert(0, '/home/koderbot/codex-runs/fbl5/pylib')
import mpmath as mp
mp.mp.prec = 200
t = -2.9741810598950114e-05; v = 2216397.0
t2 = t * t; den = v + t2; y = t2 / den; z = v / den
print('y', y, 'z', z.hex())
bp = mp.betainc(0.5, v / 2, 0, mp.mpf(y), regularized=True)   # I_y(0.5, v/2)
bpf = float(bp)
print('bp', bp, float.hex(bpf))
exact = mp.mpf(0.5) + bp / 2
print('exact 0.5 + bp/2 ->', float.hex(float(exact)))
w = 0.5 + (0.5 - bpf)          # TOMS un-swap
print('TOMS w', w.hex(), '-> 1 - 0.5w', (1 - 0.5 * w).hex())
print('0.5 + 0.5*bpf', (0.5 + 0.5 * bpf).hex())
print('excel 0x3fe00018e21d85b4, ours 0x3fe00018e21d85b5')
