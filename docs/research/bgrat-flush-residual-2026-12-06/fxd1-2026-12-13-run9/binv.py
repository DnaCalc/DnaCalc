"""Trace BETA.INV/BETAINV bank rows through the hooked probe; score stop rules that truncate the Newton path.
usage: binv.py FUNC[,FUNC] [cache]"""
import sys, json, struct, subprocess, pickle, os, math
import numpy as np
P = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-t/debug/fxprobet'
def fh(h): return struct.unpack('>d', bytes.fromhex(h[2:]))[0]
funcs = sys.argv[1].split(',')
CACHE = '/tmp/fxd1_binv_%s.pkl' % '_'.join(funcs)
if os.path.exists(CACHE):
    R = pickle.load(open(CACHE, 'rb'))
else:
    rows = []
    for f in funcs:
        for l in open('/home/koderbot/codex-runs/fxd1/w13/bank/%s.trace.jsonl' % f):
            r = json.loads(l)
            if all(isinstance(v, str) and v.startswith('0x') and len(v) == 18 for v in r['args']):
                rows.append(r)
    R = []
    for s in range(0, len(rows), 500):
        part = rows[s:s + 500]
        inp = ''.join('%s\t%s\n' % (r['function'], json.dumps(r['args'])) for r in part)
        p = subprocess.run([P], input=inp, capture_output=True, text=True, env={'FXD1_DBG': '1', 'BETA_TRACE': '1'})
        cur = []; k = 0
        for l in p.stderr.split('\n'):
            if l.startswith('it '):
                t = l.split()
                cur.append((int(t[1]), fh('0x' + t[3]), fh('0x' + t[7]), fh('0x' + t[11]), fh('0x' + t[13]), fh('0x' + t[5]), int(t[17])))  # it, x, df, corr, best, cdf, trials
            elif l.startswith('ROW '):
                r = part[k]; k += 1
                R.append({'f': r['function'], 'args': r['args'], 'exp': r['expected'], 'act': r['actual'], 'mine': l[4:].strip(), 'tr': cur}); cur = []
        assert k == len(part), (k, len(part))
    pickle.dump(R, open(CACHE, 'wb'))
def norm(v): return {'error:Num': 'error:Num'}.get(v, v)
same = sum(1 for r in R if r['mine'] == r['exp'])
print('rows', len(R), 'probe answer equals Excel', same, '; with a trace', sum(1 for r in R if r['tr']))
# map a unit-interval root to the published answer: rows with bounds scale it; restrict scoring to rows without bounds (or A=0,B=1)
def unit(r):
    a = r['args']
    return len(a) == 3 or (len(a) == 5 and fh(a[3]) == 0.0 and fh(a[4]) == 1.0)
U = [r for r in R if unit(r) and r['tr'] and r['exp'].startswith('0x')]
print('unit-interval rows with a trace and a number', len(U), 'of which the engine matches', sum(1 for r in U if r['mine'] == r['exp']))
def ans_rule(r, c, pub):
    for (it, x, df, corr, best, cdf, trials) in r['tr']:
        if abs(corr) <= c * abs(x):
            v = best if pub == 'best' else x
            return '0x%016x' % struct.unpack('<Q', struct.pack('<d', v))[0]
    return r['mine']
base = sum(1 for r in U if r['mine'] == r['exp'])
for pub in ('best', 'x'):
    for c in (1e-16, 2.2e-16, 4.4e-16, 1e-15, 1e-14, 3e-14, 1e-13, 1e-12, 1e-11, 1e-10):
        got = [ans_rule(r, c, pub) == r['exp'] for r in U]
        gain = sum(1 for r, g in zip(U, got) if g and r['mine'] != r['exp']); loss = sum(1 for r, g in zip(U, got) if not g and r['mine'] == r['exp'])
        print('pub %-4s c %.1e  matched %d  (+%d / -%d)' % (pub, c, sum(got), gain, loss))
