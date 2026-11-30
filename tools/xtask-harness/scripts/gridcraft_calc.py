"""GridCraft's calculation-engine scenarios (crates/calc/src/tests.rs) as cell-context cases (dc-n59z1).

A scenario test is a straight line of `t.set("A1", "input")` and assertions on `t.num("X")` or `t.get("X")`.
Each assertion on a formula cell becomes one case: the layout is every other cell as set so far (last write wins),
the case's formula is the asked cell's own formula, and the expectation is GridCraft's assertion. A test line the
extractor does not read (a loop, a direct workbook or calculator edit, a computed input) ends that test's extraction;
the cases before it stay, the rest is counted under the reason.
"""
import hashlib, re, struct


def bits(x):
    return '0x%016x' % struct.unpack('>Q', struct.pack('>d', float(x)))[0]


ERR = {'Value': '#VALUE!', 'Ref': '#REF!', 'Spill': '#SPILL!', 'Num': '#NUM!', 'Div0': '#DIV/0!', 'Name': '#NAME?', 'NA': '#N/A',
       'Calc': '#CALC!', 'Null': '#NULL!'}
STR = r'"((?:[^"\\]|\\.)*)"'
NUM = r'-?[0-9][0-9_]*(?:\.[0-9_]*)?(?:[eE][-+]?[0-9]+)?(?:_?f64)?'


def unescape(s):
    return s.replace('\\"', '"').replace('\\\\', '\\')


def number_of(text):
    t = text.strip().replace('_', '')
    if t.endswith('f64'):
        t = t[:-3]
    return float(t)


def cell_input(text):
    """The typed cell form of a GridCraft input string, or None when Excel would read it another way."""
    if text.startswith('='):
        return text
    if re.fullmatch(r'-?[0-9]+(\.[0-9]+)?', text):
        return bits(float(text))
    if re.fullmatch(r'[A-Za-z][A-Za-z ]*', text) and text.lower() not in ('true', 'false'):
        return 'text:' + text
    return None


def expectation(left, right):
    """GridCraft's expectation for one asked cell: left is `num` or `get`, right the expected-value text."""
    r = right.strip()
    if left == 'num':
        if re.fullmatch(NUM, r):
            return {'kind': 'number', 'bits': bits(number_of(r)), 'relative_tolerance': 0.0}
        return None
    m = re.fullmatch(r'Value::Error\(CellError::(\w+)\)', r)
    if m and m.group(1) in ERR:
        return {'kind': 'error', 'code': ERR[m.group(1)]}
    m = re.fullmatch(r'Value::(?:Number|from)\((' + NUM + r')\)', r)
    if m:
        return {'kind': 'number', 'bits': bits(number_of(m.group(1))), 'relative_tolerance': 0.0}
    m = re.fullmatch(r'Value::Bool\((true|false)\)', r)
    if m:
        return {'kind': 'logical', 'value': m.group(1) == 'true'}
    return None


def tests_of(text):
    for m in re.finditer(r'#\[test\]\s*(?:#\[[^\]]*\]\s*)*fn (\w+)\(\)\s*\{', text):
        depth, i = 1, m.end()
        while i < len(text) and depth:
            depth += {'{': 1, '}': -1}.get(text[i], 0)
            i += 1
        yield m.group(1), text[m.end():i - 1], m.end()


def extract_calc(root):
    path = root / 'crates/calc/src/tests.rs'
    rel = 'crates/calc/src/tests.rs'
    text = path.read_text(encoding='utf-8')
    cases, skipped = [], {}

    def skip(why):
        skipped[why] = skipped.get(why, 0) + 1

    for name, body, start in tests_of(text):
        cells, live = {}, True
        base_line = text.count('\n', 0, start) + 1
        for k, line in enumerate(body.split('\n')):
            s = line.strip()
            lineno = base_line + k
            if not live or not s or s.startswith('//') or s.startswith('let mut t = T::new()'):
                continue
            if re.match(r'let (mut )?t\b', s) and not s.startswith('let mut t = T::new()'):
                skip('scenario starts from another setup (iteration, helper book)')
                live = False
                continue
            m = re.fullmatch(r't\.set\(' + STR + r',\s*' + STR + r'\);', s)
            if m:
                at, inp = m.group(1), unescape(m.group(2))
                if inp == '':
                    cells.pop(at, None)
                    continue
                form = cell_input(inp)
                if form is None:
                    skip('input Excel would read differently or an unmodelled literal')
                    live = False
                else:
                    cells[at] = form
                continue
            m = re.fullmatch(r'assert_eq!\(t\.(num|get)\(' + STR + r'\),\s*(.*?)(?:,\s*"[^"]*")?\);', s)
            pairs = []
            if m:
                pairs = [(m.group(1), m.group(2), m.group(3))]
            else:
                m = re.fullmatch(r'assert_eq!\(\(((?:t\.num\(' + STR + r'\),?\s*)+)\),\s*\(([^)]*)\)\);', s)
                if m:
                    ats = re.findall(r't\.num\(' + STR + r'\)', m.group(1))
                    vals = [v.strip() for v in m.group(len(m.groups())).split(',')]
                    if len(ats) == len(vals):
                        pairs = [('num', a, v) for a, v in zip(ats, vals)]
            if pairs:
                for kind, at, want in pairs:
                    exp = expectation(kind, want)
                    form = cells.get(at)
                    if exp is None:
                        skip('expectation is not a literal')
                    elif form is not None and re.search(r'\b(RAND|RANDBETWEEN|RANDARRAY|NOW|TODAY)\(', form):
                        skip('volatile formula')
                    elif form is None or not form.startswith('='):
                        skip('asked cell holds no formula')
                    else:
                        layout = {a: v for a, v in cells.items() if a != at}
                        cases.append({'name': name, 'at': at, 'formula': form, 'layout': layout, 'expect': exp,
                                      'source': '%s:%d' % (rel, lineno)})
                continue
            if re.match(r'(t\.wb|t\.calc|for |while |let |if |loop|\}|assert)', s) or 't.' in s:
                if s.startswith('let ') and 't.' not in s:
                    continue
                skip('line not read: ' + ('a direct edit or loop' if 't.' in s or s.startswith(('for', 'while', 'loop', 'if')) else 'assertion shape'))
                live = False
    return cases, skipped


def to_set(commit, cases):
    layouts, out = {}, []
    seen = {}
    for c in cases:
        sheet = {'sheets': [{'name': 'Sheet1', 'cells': c['layout']}], 'names': {}}
        key = hashlib.sha1(repr(sorted(c['layout'].items())).encode()).hexdigest()[:10]
        layouts['l' + key] = sheet
        at = 'Sheet1!' + c['at']
        h = hashlib.sha1((key + at + c['formula']).encode()).hexdigest()[:10]
        seen[h] = seen.get(h, 0) + 1
        import json
        resolved = dict(sheet, at=at, formula=c['formula'])
        sha = hashlib.sha256(json.dumps(resolved, sort_keys=True, separators=(',', ':'), ensure_ascii=True).encode()).hexdigest()
        fn = re.match(r'=([A-Z][A-Z0-9.]*)\(', c['formula'])
        out.append({'id': 'gcc-%s-%d' % (h, seen[h]), 'function': fn.group(1) if fn else 'FORMULA', 'layout': 'l' + key, 'at': at,
                    'formula': c['formula'], 'layout_sha': sha,
                    'external': {'suite': 'gridcraft', 'source': c['source'], 'commit': commit, 'expect': c['expect']}})
    return {'format': 'dnacalc-cell-context/1', 'family': 'gridcraft-calc', 'layouts': layouts, 'cases': out}
