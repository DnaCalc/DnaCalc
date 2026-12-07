import sys, json, struct, math; sys.path.insert(0, '.')
import ts, eng
bits = lambda x: struct.unpack('>Q', struct.pack('>d', x))[0]
fb = lambda b: struct.unpack('>d', struct.pack('>Q', b))[0]
edge = 1.7976931348623157e308 / -math.log(0.1)
rows = []
for j in range(-6, 7):
    a = fb(bits(edge) + j)
    rows.append([0.1, a, 1, True]); rows.append([0.9, 1, a, True])
xl, p = ts.ask('BETA.DIST', rows, timeout=600)
en = eng.eng('BETA.DIST', rows)
for r, a, b in zip(rows, xl, en):
    print(['%016x' % bits(v) if isinstance(v, float) else v for v in r], 'excel', a, 'engine', b, '' if a == b else 'DIFF')
print('differ', sum(a != b for a, b in zip(xl, en)), 'of', len(rows), ts.builds(p)[0])
json.dump(dict(rows=rows, excel=xl, engine=en, build=ts.builds(p)[0]), open('unit_edge.json', 'w'))
