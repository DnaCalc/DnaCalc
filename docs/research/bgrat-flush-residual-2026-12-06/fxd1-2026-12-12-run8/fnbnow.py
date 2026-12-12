"""Re-run fnb's recorded differing rows for given functions on master's engine (probe2 hard and soft)."""
import json, glob, subprocess, sys, collections
P = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-dbg/debug/fxprobe'
S = '/home/koderbot/projects/DnaCalc/DnaCalc-lb1/target/fxprobe-soft/debug/fxprobe'
want = set(sys.argv[1:])
rows = {}
for f in ['/home/koderbot/codex-runs/fnb/misses.jsonl'] + sorted(glob.glob('/home/koderbot/codex-runs/fnb/mt/*.jsonl')):
    for l in open(f):
        try: r = json.loads(l)
        except Exception: continue
        if r.get('function') not in want: continue
        a = r.get('actual', '')
        if isinstance(a, str) and a.startswith('excluded:'): continue
        if any(v is None for v in r["args"]): continue
        key = (r["function"], json.dumps(r["args"]))
        rows[key] = r
def norm(v):
    m = {'error:Num': '#NUM!', 'error:Div0': '#DIV/0!', 'error:Value': '#VALUE!', 'error:NA': '#N/A'}
    return m.get(v, v)
items = list(rows.values())
def conv(a):
    out = []
    for v in a:
        if isinstance(v, str) and v.startswith('0x'): out.append(v)
        elif isinstance(v, bool): out.append(v)
        else: out.append(v)
    return out
inp = ''.join('%s\t%s\n' % (r['function'], json.dumps(conv(r['args']))) for r in items)
hard = subprocess.run([P], input=inp, capture_output=True, text=True).stdout.split('\n')
soft = subprocess.run([S], input=inp, capture_output=True, text=True).stdout.split('\n')
c = collections.Counter(); left = collections.defaultdict(list)
for r, h, s in zip(items, hard, soft):
    e = norm(r['expected']); h, s = norm(h.strip()), norm(s.strip())
    f = r['function']; c[(f, 'rows')] += 1
    if h == e or s == e: c[(f, 'match')] += 1
    else: left[f].append((r['args'], e, h))
for f in sorted(want):
    print('%-14s recorded %4d  now differ %4d' % (f, c[(f, 'rows')], c[(f, 'rows')] - c[(f, 'match')]))
json.dump(left, open('left.json', 'w'))
