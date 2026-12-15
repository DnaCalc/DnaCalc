"""Write a skilled game for the Windows check: lines of clock, cursor row, cursor column, new-sheet flag.

python make-play.py out.tsv [pieces]    The model in check-trace.py picks the moves; Excel must then agree with it.
"""
import copy, importlib.util, pathlib, sys

src = pathlib.Path(__file__).with_name("check-trace.py").read_text(encoding="utf-8").split("\nbad = steps")[0]
ns = {}
exec(compile(src, "check-trace.py", "exec"), ns)
Game, fits = ns["Game"], ns["fits"]


def cost(g, b, stack):
    cols = list(zip(*b))
    hs = [next((20 - i for i, v in enumerate(c) if v), 0) for c in cols]
    holes = sum(1 for c, h in zip(cols, hs) for v in c[20 - h:] if not v)
    full = sum(all(r) for r in b)
    n = 9 if stack else 10
    bumps = sum(abs(hs[i] - hs[i + 1]) for i in range(n - 1))
    gain = -60 if full == 4 else (full * (4 if stack and max(hs) < 12 else -8))
    return holes * 9 + bumps + sum(hs) * 0.5 + gain + (hs[9] * 8 if stack and full < 4 and max(hs) < 13 else 0)


out = []
t = 46000.25
pieces = int(sys.argv[2]) if len(sys.argv) > 2 else 90
seen = {}
for flag, stack in ((True, True), (False, False)):
    t += 0.001 + (0.0123 if stack else 0.02)
    seed = int(t % 1 * 864000)
    g = Game(["", seed, -1, 0, 0, 0, 0, 0, 0, t, 1, "last row: none yet", ",".join(["0"] * 200)])
    g.spawn(t)
    g.cr = 0
    out.append((t, 12, 4, flag))

    def go(row, col):
        global t
        t += 0.06 / 86400
        g.step(t, row, col)
        out.append((t, row, col, flag))

    while g.n < pieces and g.phase != 3:
        best = None
        for turns in range(4):
            for col in range(1, 11):
                h = copy.deepcopy(g)
                h.step(h.tick, 12, 12)
                h.step(h.tick, 12, h.x + 1)
                for part in ((12 - turns, h.x + 1), (12 - turns, col), (20, col)):
                    n = h.n
                    h.step(h.tick, *part)
                if h.n == n + 1 or h.phase == 2:
                    c = cost(h, h.b, stack)
                    if best is None or c < best[0]:
                        best = (c, turns, col)
        _, turns, col = best
        go(12, 12)
        go(12, g.x + 1)
        if turns:
            go(12 - turns, g.x + 1)
        go(12 - turns, col)
        go(20, col)
        if g.phase == 2:
            seen[g.last.split(" = ")[0].count(",") and "apart" or g.last.rsplit("×")[-1] if "×" in g.last else "1"] = g.last
            t += 0.2 / 86400
            go(12, 12)
with open(sys.argv[1], "w", encoding="utf-8", newline="\n") as f:
    for a, row, col, flag in out:
        f.write(f"{a!r}\t{row}\t{col}\t{str(flag).upper()}\n")
print(len(out), "steps", seen)
