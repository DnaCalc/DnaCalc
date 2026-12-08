"""Answer 10 E6 bgrat grid as a held-out check (pt9a, dc-6332.13)."""
import sys, json, struct, subprocess, collections; sys.path.insert(0, '.')
import ts, eng
bits = lambda x: struct.unpack('>Q', struct.pack('>d', x))[0]
fb = lambda b: struct.unpack('>d', struct.pack('>Q', b))[0]
rows = []
for a in [15, 16, 32, 50, 96, 118, 200, 320]:
    for b in [1/16, 1/4, 1/2, 3/4, 15/16]:
        for x in [3/4, 7/8, 15/16, 31/32, 63/64, 127/128]:
            for j in range(-4, 5): rows.append([fb(bits(x) + j), a, b, True])
xl, p = ts.ask('BETA.DIST', rows, timeout=900); en = eng.eng('BETA.DIST', rows)
d = [(r, a, b) for r, a, b in zip(rows, xl, en) if a != b]
print('E6 BETA.DIST', len(rows), 'differ', len(d), ts.builds(p)[0])
if d:
    out = subprocess.run(['probe_amd.bin'], input=''.join('BETA.DIST ' + ' '.join(eng.tok(v) for v in r) + '\n' for r, a, b in d), capture_output=True, text=True).stdout.split()
    print('  amd-model equal', sum(o == a for o, (r, a, b) in zip(out, d)), 'of', len(d))
    c = collections.Counter((r[1], r[2]) for r, a, b in d); print('  by shape', c.most_common(10))
    for x in d[:6]: print('  ', x)
json.dump(dict(rows=rows, excel=xl, engine=en, build=ts.builds(p)[0]), open('e6.json', 'w'))
