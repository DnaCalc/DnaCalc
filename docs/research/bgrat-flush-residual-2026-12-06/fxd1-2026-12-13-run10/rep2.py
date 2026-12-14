import json, struct, subprocess, collections
P = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-t/debug/fxprobet'
def fh(h): return struct.unpack('>d', bytes.fromhex(h[2:]))[0]
def hx(v): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', v))[0]
pick = json.load(open('/home/koderbot/codex-runs/fxo2/beta-ask-11.json')); live = json.load(open('/home/koderbot/codex-runs/fxo2/beta-live-11.json'))
cases = [(r['args'], l['expected_bits']) for r, l in zip(pick, live)]
cases += [(['0x0b1bc71eb46760a6','0x4002000000000000','0x3ff599999999999a'],'0x28706d5cc886aadd'),
     (['0x08bf590d265cdc02','0x4018c2531348eac3','0x4050161ce2e41938'],'0x36bdb6fd6b09d482'),
     (['0x047a98c79be968d6','0x404f6a495a0d47d4','0x40514df5a059ce32'],'0x3edc989ba3013884')]
inp = ''.join('BETA.INV\t%s\n' % json.dumps(a) for a, e in cases)
p = subprocess.run([P], input=inp, capture_output=True, text=True, env={'FXD1_DBG': '1', 'BETA_TRACE': '1'})
R = []; cur = []; k = 0
for l in p.stderr.split('\n'):
    if l.startswith('it '):
        t = l.split()
        cur.append((int(t[1]), fh('0x' + t[3]), fh('0x' + t[7]), fh('0x' + t[11]), fh('0x' + t[13]), fh('0x' + t[5]), int(t[17])))
    elif l.startswith('ROW '):
        a, e = cases[k]; k += 1
        R.append({'args': a, 'exp': e, 'mine': l[4:].strip(), 'tr': cur}); cur = []
print('cases', len(R), 'engine matches', sum(r['mine'] == r['exp'] for r in R))
def rule(r, kind):
    tr = r['tr']
    for k in range(1, len(tr)):
        it, x, df, corr, best, cdf, trials = tr[k]; p = tr[k - 1]
        if cdf != p[5]: continue
        if kind == 'grow' and abs(corr) > abs(p[3]): return hx(best)
        if kind == 'any': return hx(best)
    return r['mine']
for kind in ('any', 'grow'):
    got = [rule(r, kind) == r['exp'] for r in R]
    gain = sum(1 for r, g in zip(R, got) if g and r['mine'] != r['exp']); loss = sum(1 for r, g in zip(R, got) if not g and r['mine'] == r['exp'])
    print(kind, sum(got), '+%d -%d' % (gain, loss))
import pickle; pickle.dump(R, open('/tmp/fxd1_rep2.pkl', 'wb'))
def bits(v): return struct.unpack('<q', struct.pack('<d', v))[0]
print('--- engine misses')
for r in R:
    if r['mine'] == r['exp']: continue
    a = [fh(v) for v in r['args']]; tr = r['tr']; e = fh(r['exp'])
    on = [t[0] for t in tr if t[1] == e]
    reps = [k for k in range(1, len(tr)) if tr[k][5] == tr[k-1][5]]
    print('p %.3g a %.4g b %.4g n %d  excel-on-path %s  repeats %s  grow %s' % (a[0], a[1], a[2], len(tr), on, reps[:12],
          [k for k in reps if abs(tr[k][3]) > abs(tr[k-1][3])][:8]))
    if on:
        j = on[0]
        for t in tr[max(0, j-2):j+4]:
            print('    it %d x %s cdf %s df %.4e corr %.6e best %s trials %d' % (t[0], hx(t[1]), hx(t[5]), t[2], t[3], hx(t[4]), t[6]))
