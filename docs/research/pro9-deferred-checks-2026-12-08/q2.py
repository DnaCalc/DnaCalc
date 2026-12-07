import sys, json, math, time, collections; sys.path.insert(0, '/home/koderbot/codex-runs/pt9a')
import ts, eng
ns = [int(x) for x in sys.argv[1].split(',')]
rows1 = []
for n in ns:
    for p in [0.1, 0.3, 0.5, 0.7, 0.9]:
        m = math.floor(n * p)
        for k in sorted(set([m - 3, m - 1, m, m + 1, m + 3, 0, 1, n - 2, n - 1])):
            rows1.append([k, n, p, True])
t = time.time()
xl1, p = ts.ask('BINOM.DIST', rows1, timeout=900); en1 = eng.eng('BINOM.DIST', rows1)
print('stage1 BINOM.DIST', len(rows1), 'secs', round(time.time() - t, 1), 'differ', sum(a != b for a, b in zip(xl1, en1)))
rows2 = []
for r, F in zip(rows1, xl1):
    if F.startswith('e') or F in ('0000000000000000',): continue
    Fv = __import__('struct').unpack('>d', bytes.fromhex(F))[0]
    for v in [math.nextafter(Fv, 0), Fv, math.nextafter(Fv, 2)]:
        if 0 < v < 1: rows2.append([r[1], r[2], v])
res = {}
for f in ['BINOM.INV', 'CRITBINOM']:
    t = time.time()
    xl2, p = ts.ask(f, rows2, timeout=900); en2 = eng.eng(f, rows2)
    d = [(r, a, b) for r, a, b in zip(rows2, xl2, en2) if a != b]
    print('stage2', f, len(rows2), 'secs', round(time.time() - t, 1), 'differ', len(d)); [print('  ', x) for x in d[:6]]
    res[f] = dict(rows=rows2, excel=xl2, engine=en2)
json.dump(dict(stage1=dict(rows=rows1, excel=xl1, engine=en1), stage2=res), open('q2-%s.json' % sys.argv[1].replace(',', '_'), 'w'))
