import sys, json, collections; sys.path.insert(0, '/home/koderbot/codex-runs/pt9a')
import ts, eng
def S(k):  # 2k+1 values with mean 0 and sample variance exactly 1 (sum of squares 2k)
    return [-1.0] * k + [0.0] + [1.0] * k
rows_ft, rows_fd = [], []
for k in range(1, 16):
    for l in range(1, 16):
        if k == l: continue
        rows_ft.append([('col', S(k)), ('col', S(l))])
        rows_fd.append([1, 2 * k, 2 * l])
xl1, p = ts.ask('F.TEST', rows_ft); en1 = eng.eng('F.TEST', rows_ft)
xl2, p = ts.ask('FDIST', rows_fd); en2 = eng.eng('FDIST', rows_fd)
xl3, p = ts.ask('F.DIST', [r + [True] for r in rows_fd]); en3 = eng.eng('F.DIST', [r + [True] for r in rows_fd])
print('E9 F.TEST', len(rows_ft), 'differ', sum(a != b for a, b in zip(xl1, en1)), ' FDIST differ', sum(a != b for a, b in zip(xl2, en2)), ' F.DIST differ', sum(a != b for a, b in zip(xl3, en3)))
# E10 width: BETA.DIST(w z, a, b, FALSE/TRUE, 0, w) vs unit; widths 2^m, 3, 5; affine [A, B]
rows = []
for a, b in [(2, 3), (0.5, 2.5), (5, 1.5), (7, 11), (1.5, 0.75)]:
    for z in [j / 16 for j in range(1, 16)]:
        for w in [2.0**-10, 1, 2.0**10, 3, 5]:
            for cum in [False, True]:
                rows.append([w * z, a, b, cum, 0, w])
        for A, B in [(-2, 6), (1, 3), (-1e3, 1e3), (0.1, 0.7)]:
            for cum in [False, True]:
                rows.append([A + z * (B - A), a, b, cum, A, B])
try:
    xl4, p = ts.ask('BETA.DIST', rows); en4 = eng.eng('BETA.DIST', rows)
    d = [(r, a, b) for r, a, b in zip(rows, xl4, en4) if a != b]
    print('E10', len(rows), 'differ', len(d)); [print(x) for x in d[:10]]
except Exception as e:
    print('E10 ERR', str(e)[:120]); xl4 = en4 = None
json.dump(dict(e9=[xl1, en1, xl2, en2, xl3, en3], e10=dict(rows=rows, excel=xl4, engine=en4)), open('e9e10.json', 'w'))
