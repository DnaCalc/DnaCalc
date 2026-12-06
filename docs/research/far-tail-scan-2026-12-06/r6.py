import ts, eng, json, random, math, subprocess, hashlib
OLD = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new2.bin'; NEW = '/home/koderbot/codex-runs/fbl5/w/fbl5_probe_new3.bin'
def run(fn, rows, binp):
    text = '\n'.join(fn + ' ' + ' '.join(eng.h(a) for a in r) for r in rows) + '\n'
    return subprocess.run([binp], input=text, capture_output=True, text=True, check=True).stdout.split('\n')[:len(rows)]
def same(e, x):
    if x.startswith('e:'): return e.startswith('E:') and ('Div0' in e) == (x == 'e:#DIV/0!')
    return e == x
random.seed(9090)
rows = []
for i in range(120000):
    n = random.randint(5, 6000); p = math.exp(random.uniform(math.log(1e-8), math.log(0.95)))
    mean = n * p
    s = min(n - 1, max(1, int(mean + random.uniform(-2, 10) * math.sqrt(mean * (1 - p)) + 1)))
    s2 = n - 1 if random.random() < 0.8 else random.randint(s, n)
    rows.append((float(n), p, float(s), float(s2)))
e0 = run("BINOM.DIST.RANGE", rows, OLD); e1 = run("BINOM.DIST.RANGE", rows, NEW)
diff = [(r, a, b) for r, a, b in zip(rows, e0, e1) if a != b]
blob = json.dumps([[ts.h(v) for v in r] + [a, b] for r, a, b in diff]).encode()
print('fresh rows', len(rows), 'old and new engine differ on', len(diff), 'frozen sha256', hashlib.sha256(blob).hexdigest()[:16])
xl = ts.ask("BINOM.DIST.RANGE", [r for r, a, b in diff])
print('frozen separators: before', sum(1 for (r, a, b), x in zip(diff, xl) if same(a, x)), ' after', sum(1 for (r, a, b), x in zip(diff, xl) if same(b, x)), 'of', len(diff))
# and an unselected control sample
ctl = rows[:30000]
xlc = ts.ask("BINOM.DIST.RANGE", ctl, chunk=15000)
print('controls (first 30,000 rows): before', sum(1 for e, x in zip(e0[:30000], xlc) if same(e, x)), ' after', sum(1 for e, x in zip(e1[:30000], xlc) if same(e, x)))
import bank
allrows = []
for fn, items in json.load(open('r5-diff.json')):
    allrows += [(r, x, b) for r, x, b, a in items]
allrows += [([ts.h(v) for v in r], x, a) for (r, a, b), x in zip(diff, xl)]
bank.write('BINOM.DIST.RANGE-top-tail-div0', 'BINOM.DIST.RANGE', 'fbl5/w r2.json r3.json r4.json r6 (engine before = master f186da76c)', allrows,
           'BINOM.DIST.RANGE(n, p, s, n-1) rows where Excel answers #DIV/0! (subnormal top tail) or the edge rows around it (dc-7me49, smart-fuzzer cluster D)')
