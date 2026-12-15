"""Replay a trace of the no-VBA workbook against an independent model of the game.

python check-trace.py trace.tsv    columns: clock, cursor row, cursor column, state, the 200 cells, score text, bits text
"""
import math, struct, sys

SHAPES = ["1111", "11/11", "111/010", "10/10/11", "01/01/11", "011/110", "110/011"]


def kind(seed, n):
    w = []
    for i in range(7):
        v = math.sin(seed * 12.9898 + n // 7 * 78.233 + i * 37.719) * 43758.5453
        w.append((v - math.floor(v), i))
    return sorted(w)[n % 7][1]


def piece(k, n, turns):
    rows = SHAPES[k].split("/")
    v = iter(range(4 * n + 1, 4 * n + 5))
    m = [[next(v) if ch == "1" else 0 for ch in row] for row in rows]
    for _ in range(turns):
        m = [list(row) for row in zip(*m[::-1])]
    return m


def fits(b, m, x, y):
    for r, row in enumerate(m):
        for c, v in enumerate(row):
            if v and not (0 <= x + c < 10 and y + r < 20 and b[y + r][x + c] == 0):
                return False
    return True


class Game:
    def __init__(self, f):
        self.seed, self.n, self.score, self.rows, self.q, self.x, self.y, self.cr = (int(float(v)) for v in f[1:9])
        self.tick, self.phase, self.last = float(f[9]), int(f[10]), f[11]
        codes = [int(v) for v in f[12].split(",")]
        assert len(codes) == 200
        self.b = [[(codes[r * 10 + c] - 1) // 7 if codes[r * 10 + c] else 0 for c in range(10)] for r in range(20)]
        self.kinds = [[(codes[r * 10 + c] - 1) % 7 if codes[r * 10 + c] else -1 for c in range(10)] for r in range(20)]

    def key(self):
        return (self.seed, self.n, self.score, self.rows, self.q, self.x, self.y, self.cr, self.phase, self.last, self.b, self.kinds)

    def m(self):
        return piece(kind(self.seed, self.n), self.n, self.q)

    def spawn(self, t):
        self.n += 1
        self.q = self.y = 0
        m = self.m()
        self.x = (10 - len(m[0])) // 2
        self.phase, self.tick = (1 if fits(self.b, m, self.x, 0) else 3), t

    def step(self, t, row, col):
        ms = (t - self.tick) * 86400000
        if self.phase == 3:
            return
        if self.phase == 2:
            if ms >= 180:
                full = [r for r in range(20) if all(self.b[r])]
                for r in full:
                    for a in (self.b, self.kinds):
                        del a[r]
                        a.insert(0, [0 if a is self.b else -1] * 10)
                self.cr = 0
                self.spawn(t)
            return
        if col > 10:
            self.cr, self.tick = 0, t
            return
        d = row - self.cr if self.cr else 0
        self.cr = row
        for _ in range(-d if -3 <= d < 0 else 0):
            m = piece(kind(self.seed, self.n), self.n, (self.q + 1) % 4)
            for kick in (0, -1, 1, -2, 2):
                if fits(self.b, m, self.x + kick, self.y):
                    self.x += kick
                    self.q = (self.q + 1) % 4
                    break
        m = self.m()
        while self.x != col - 1 and fits(self.b, m, self.x + (1 if col - 1 > self.x else -1), self.y):
            self.x += 1 if col - 1 > self.x else -1
        lock = False
        if d > 0 and row >= 20:
            while fits(self.b, m, self.x, self.y + 1):
                self.y += 1
                self.score += 1
            lock = True
        else:
            for _ in range(d if 0 < d <= 6 else 0):
                if not lock and fits(self.b, m, self.x, self.y + 1):
                    self.y += 1
                    self.score += 1
                else:
                    lock = True
            if ms >= max(90, 700 - self.rows // 8 * 60):
                self.tick = t
                if not lock and fits(self.b, m, self.x, self.y + 1):
                    self.y += 1
                else:
                    lock = True
        if not lock:
            return
        for r, line in enumerate(m):
            for c, v in enumerate(line):
                if v:
                    self.b[self.y + r][self.x + c] = v
                    self.kinds[self.y + r][self.x + c] = kind(self.seed, self.n)
        full = [r + 1 for r in range(20) if all(self.b[r])]
        self.tick = t
        if not full:
            self.spawn(t)
            return
        total = sum(sum(self.b[r - 1]) for r in full)
        bonus = {1: 1, 2: 3, 3: 5, 4: 8}[len(full)]
        self.score += total * (1 + self.rows // 8) * bonus
        self.rows += len(full)
        refs = f"A{full[0]}:J{full[-1]}" if full[-1] - full[0] == len(full) - 1 else ",".join(f"A{r}:J{r}" for r in full)
        self.last = f"last: =SUM({refs}) = {total}" + (f" ×{bonus}" if len(full) > 1 else "")
        self.phase = 2

    def cells(self):
        g = [[str(v) if v else "" for v in row] for row in self.b]
        if self.phase == 3:
            g[self.y][self.x] = "#"
        elif self.phase == 1:
            for r, line in enumerate(self.m()):
                for c, v in enumerate(line):
                    if v:
                        g[self.y + r][self.x + c] = str(v)
        return ",".join(v for row in g for v in row)


bad = steps = locks = sums = overs = games = 0
prev = None
for no, line in enumerate(open(sys.argv[1], encoding="utf-8-sig"), 1):
    clock, row, col, state, cells, score, bits = line.rstrip("\r\n").split("\t")
    f = state.split("|")
    now = Game(f)
    want = None
    if prev and prev[0] == f[0]:
        want = Game(prev)
        was = want.n, want.phase
        want.step(float(clock), int(row), int(col))
        steps += 1
        locks += want.n != was[0]
        sums += want.phase == 2 and was[1] != 2
        overs += want.phase == 3 and was[1] != 3
    else:
        games += 1
    errors = []
    if want and want.key() != now.key():
        errors.append(f"state: want {want.key()[:10]} got {now.key()[:10]}")
    if want and abs(want.tick - now.tick) > 2e-10:
        errors.append("last fall time")
    if cells != now.cells():
        errors.append("cells differ from the state")
    if score != f"{now.score:,}" or bits != "bits " + struct.pack(">d", now.score).hex():
        errors.append(f"score {score} {bits}")
    if errors:
        bad += 1
        if bad <= 5:
            print(no, "; ".join(errors))
    prev = f
print(f"{games} games, {steps} steps checked, {locks} pieces landed, {sums} row sums, {overs} game overs, {bad} wrong")
sys.exit(bad > 0)
