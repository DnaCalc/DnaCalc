import pickle, numpy as np
F = pickle.load(open('/tmp/fxd1_flip.pkl', 'rb')); A = F['allowed']; frac = F['frac']; K = 3
wrong = ~A[:, K] & (A.sum(1) > 0)
up = wrong & A[:, K + 1]; down = wrong & A[:, K - 1]
up_far = wrong & ~A[:, K + 1] & A[:, K + 2:].any(1); down_far = wrong & ~A[:, K - 1] & A[:, :K - 1].any(1)
print('wrong', wrong.sum(), 'need +1 (allowed)', up.sum(), 'need -1', down.sum(), 'need >=+2 only', up_far.sum(), 'need <=-2 only', down_far.sum())
for nm, m in (('need +1', up), ('need -1', down)):
    print(nm, 'frac quantiles', np.percentile(frac[m], [0, 10, 25, 50, 75, 90, 100]).round(3))
    h, e = np.histogram(frac[m], bins=10, range=(-0.5, 0.5)); print('   hist', h)
# rows that are correct but whose threshold sits between 0 and +1 / 0 and -1 (informative 'no flip')
noflip_up = A[:, K] & ~A[:, K + 1]; noflip_down = A[:, K] & ~A[:, K - 1]
for nm, m in (('no flip up (Excel k<=0, k=+1 excluded)', noflip_up), ('no flip down', noflip_down)):
    h, e = np.histogram(frac[m], bins=10, range=(-0.5, 0.5)); print(nm, m.sum(), 'hist', h)
