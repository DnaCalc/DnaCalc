import pickle, struct
exec(open('/tmp/fxd1_rep4.py').read().split('never = ')[0])
def fp(r): return fh(r['args'][0])
for T in (1e-300, 1e-290, 1e-280, 1e-270, 1e-262, 5e-261, 1e-259, 1e-256, 3.4e-254, 1e-253, 1e-250, 1e-240, 1e-200):
    gate = lambda r, k, t, T=T: fp(r) < T
    ea = evaluate(A, False, gate, 'bank'); eb = evaluate(B, False, gate, 'fxo2')
    print('p < %-8.3g bank valid %d/%d base %d got %d (+%d -%d) | fxo2 valid %d/%d base %d got %d (+%d -%d)' % ((T,) + ea + eb))
