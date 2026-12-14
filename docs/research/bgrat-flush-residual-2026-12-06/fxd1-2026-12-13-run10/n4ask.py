"""Ask Excel BETA.INV for n4rows.json (10 per request), then judge: which rows took the stop at the first CDF repeat."""
import sys, json, struct
sys.path.insert(0, '/home/koderbot/codex-runs/fxd1/w')
def fh(h): return struct.unpack('<d', struct.pack('<Q', int(h, 16)))[0]
def hx(v): return '0x%016x' % struct.unpack('<Q', struct.pack('<d', v))[0]
fn = sys.argv[1]; rows = json.load(open(fn))
if len(sys.argv) < 3 or sys.argv[2] != 'judge':
    import xl
    todo = [i for i, r in enumerate(rows) if 'xl' not in r]
    for s in range(0, len(todo), 10):
        part = todo[s:s + 10]
        try:
            ans = xl.ask('BETA.INV', [[fh(a) for a in rows[i]['args']] for i in part], timeout=300)
        except Exception as ex:
            print('ask failed', s, ex, flush=True); continue
        for i, v in zip(part, ans): rows[i]['xl'] = hx(v) if isinstance(v, float) else str(v)
        json.dump(rows, open(fn, 'w')); print('asked', s + len(part), flush=True)
from collections import Counter
c = Counter()
for r in rows:
    if 'xl' not in r: c['unasked'] += 1; continue
    p = fh(r['args'][0])
    k = 'ours' if r['xl'] == r['ours'] else ('stop' if r['xl'] == r['stop_at_first_repeat'] else 'neither')
    c[('p<1e-253' if p < 1e-253 else 'p>=1e-253', k)] += 1
    if k == 'neither': print('NEITHER', r['args'], 'xl', r['xl'], 'ours', r['ours'], 'stop', r['stop_at_first_repeat'])
for k in sorted(c, key=str): print(k, c[k])
