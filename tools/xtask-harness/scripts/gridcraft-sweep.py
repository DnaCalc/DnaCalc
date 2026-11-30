#!/usr/bin/env python3
"""GridCraft's function test cases as a DNA Calc sweep (dc-n59z1, epic dc-pun0y).

  python3 -I tools/xtask-harness/scripts/gridcraft-sweep.py pull    [--dir D]            clone or update GridCraft (default dir ~/codex-runs/gt1/gridcraft)
  python3 -I tools/xtask-harness/scripts/gridcraft-sweep.py extract [--dir D] [--report] write the case set and the extraction report
  python3 -I tools/xtask-harness/scripts/gridcraft-sweep.py ask     [--out DIR]          ask Excel (Touchstone sheet cases); writes DIR/gridcraft.json
  python3 -I tools/xtask-harness/scripts/gridcraft-sweep.py overlay [--answers DIR]      GridCraft expectation vs Excel -> overlay.json
  python3 -I tools/xtask-harness/scripts/gridcraft-sweep.py run     [--dir D] [--out DIR] pull, extract, ask, overlay and print what is new, changed, removed

GridCraft (storytold/gridcraft, Apache-2.0) is read from a folder outside every repository. `extract` turns each
single-statement `ev("FN", vec![...])` test assertion of crates/functions into our own data: the formula (exact
literals), GridCraft's expectation, and the case's source (file:line, commit). The set is written as the cell-context
family `gridcraft` (tools/xtask-harness/cell-context/gridcraft.json), so the existing asker (cell-context-ask.py) and
`cargo xtask cells judge` carry the verdict: DNA Calc is judged against Excel only. `overlay` lists the cases where
GridCraft's expectation differs from Excel's answer (migration/external-suites/gridcraft/overlay.json).

A case that cannot be written as a formula with exact literals is counted under its reason in the report, never
silently dropped: variable arguments, arithmetic on constants, literals of more than 15 significant digits (Excel
reads a formula literal to 15), results that are arrays.
"""
import argparse, hashlib, json, pathlib, re, struct, subprocess, sys, time

HERE = pathlib.Path(__file__).resolve()
sys.path.insert(0, str(HERE.parent))
import gridcraft_calc  # noqa: E402
REPO = HERE.parents[3]
DEFAULT_DIR = pathlib.Path.home() / 'codex-runs' / 'gt1' / 'gridcraft'
SET = REPO / 'tools/xtask-harness/cell-context/gridcraft.json'
SET_CALC = REPO / 'tools/xtask-harness/cell-context/gridcraft-calc.json'
SUITE = REPO / 'migration/external-suites/gridcraft'
URL = 'https://github.com/storytold/gridcraft'
AT = 'Sheet1!H10'
LAYOUT = {'sheets': [{'name': 'Sheet1', 'cells': {}}], 'names': {}}
ERRORS = {'Spill': '#SPILL!', 'Calc': '#CALC!', 'Null': '#NULL!', 'Div0': '#DIV/0!', 'Value': '#VALUE!', 'Ref': '#REF!', 'Name': '#NAME?', 'Num': '#NUM!', 'NA': '#N/A'}
NUMBER = re.compile(r'^[0-9][0-9_]*(\.[0-9_]*)?([eE][-+]?[0-9]+)?(f64)?$')


class Skip(Exception):
    pass


def bits(x):
    return '0x%016x' % struct.unpack('>Q', struct.pack('>d', float(x)))[0]


def split_args(text):
    """Top-level comma split of a Rust argument list."""
    out, depth, cur, quote, i = [], 0, '', False, 0
    while i < len(text):
        ch = text[i]
        if quote:
            cur += ch
            if ch == '\\':
                i += 1
                cur += text[i]
            elif ch == '"':
                quote = False
        elif ch == '"':
            quote = True
            cur += ch
        elif ch in '([{':
            depth += 1
            cur += ch
        elif ch in ')]}':
            depth -= 1
            cur += ch
        elif ch == ',' and depth == 0:
            out.append(cur.strip())
            cur = ''
        else:
            cur += ch
        i += 1
    if cur.strip():
        out.append(cur.strip())
    return out


def call_of(expr):
    """`name(args)` -> (name, args text) or None."""
    m = re.match(r'^([A-Za-z_][A-Za-z_0-9:]*)\((.*)\)$', expr.strip(), re.S)
    return (m.group(1), m.group(2)) if m else None


def number(expr):
    """A numeric literal or a negated one, as formula text; the literal's value."""
    e = expr.strip()
    sign = ''
    if e.startswith('-'):
        sign, e = '-', e[1:].strip()
    if not NUMBER.match(e):
        return arithmetic(sign + e)
    e = e.replace('_', '')
    if e.endswith('f64'):
        e = e[:-3]
    digits = re.sub(r'[eE].*$', '', e).replace('.', '').lstrip('0')
    if len(digits.rstrip('0')) > 15:
        raise Skip('literal of more than 15 significant digits')
    value = float(e)
    if value != value or abs(value) == float('inf') or abs(value) > 1e307:
        raise Skip('number out of the formula range')
    return sign + repr_for_excel(e), -value if sign else value


def arithmetic(expr):
    """Literals joined by + - * / and parentheses: Excel computes it in doubles as Rust does; kept as written."""
    text = expr.replace('_', '')
    text = re.sub(r'(?<=[0-9.])f64\b', '', text)
    if not re.match(r'^[-+*/(). 0-9eE]+$', text) or '**' in text or '//' in text:
        raise Skip('named constant in a number')
    for lit in re.findall(r'[0-9.]+(?:[eE][-+]?[0-9]+)?', text):
        digits = re.sub(r'[eE].*$', '', lit).replace('.', '').lstrip('0')
        if len(digits.rstrip('0')) > 15:
            raise Skip('literal of more than 15 significant digits')
    text = re.sub(r'(?<![0-9eE])(\d+)\.(?!\d)', r'\1.0', text)
    try:
        value = float(eval(text, {'__builtins__': {}}, {}))
    except Exception:
        raise Skip('arithmetic that does not evaluate')
    return text.replace(' ', ''), value


def repr_for_excel(e):
    if e.endswith('.'):
        e += '0'
    return e


def quote(s):
    return '"' + s.replace('"', '""') + '"'


def rust_string(expr):
    e = expr.strip()
    if len(e) < 2 or e[0] != '"' or e[-1] != '"':
        raise Skip('text argument is not a literal')
    body = e[1:-1]
    if '\\' in body:
        body = body.replace('\\"', '"').replace('\\\\', '\\').replace('\\n', '\n').replace('\\t', '\t')
        if '\\' in body:
            raise Skip('text literal with an escape')
    return body


def value_text(expr):
    """A Value expression (nv(..), tv(..), Value::..) as an array element."""
    c = call_of(expr)
    if c and c[0] == 'nv':
        return number(c[1])[0]
    if c and c[0] == 'tv':
        return quote(rust_string(c[1]))
    m = re.match(r'^Value::Number\((.*)\)$', expr.strip())
    if m:
        return number(m.group(1))[0]
    if expr.strip() == 'Value::Empty':
        return ''
    m = re.match(r'^Value::(?:Bool|Boolean)\((true|false)\)$', expr.strip())
    if m:
        return m.group(1).upper()
    raise Skip('array element is not a literal')


def num_list(text):
    m = re.match(r'^&\[(.*)\]$', text.strip(), re.S)
    if not m:
        raise Skip('array is not an inline slice')
    return [number(x)[0] for x in split_args(m.group(1))]


def array_value(expr):
    c = call_of(expr)
    if not c:
        raise Skip('array argument is not a literal')
    name, inner = c
    if name == 'col':
        return '{' + ';'.join(num_list(inner)) + '}'
    if name == 'row':
        return '{' + ','.join(num_list(inner)) + '}'
    if name == 'arr':
        m = re.match(r'^vec!\[(.*)\]$', inner.strip(), re.S)
        if not m:
            raise Skip('array rows are not an inline vec')
        rows = []
        for r in split_args(m.group(1)):
            mm = re.match(r'^vec!\[(.*)\]$', r.strip(), re.S)
            if not mm:
                raise Skip('array row is not an inline vec')
            rows.append(','.join(value_text(x) for x in split_args(mm.group(1))))
        return '{' + ';'.join(rows) + '}'
    raise Skip('array argument is not a literal')


def arg_text(expr):
    c = call_of(expr)
    if not c:
        raise Skip('variable argument')
    name, inner = c
    if name == 'n':
        return number(inner)[0]
    if name == 't':
        return quote(rust_string(inner))
    if name == 'b':
        if inner.strip() not in ('true', 'false'):
            raise Skip('boolean argument is not a literal')
        return inner.strip().upper()
    if name == 'e':
        code = inner.strip().split('::')[-1]
        if code not in ERRORS:
            raise Skip('error argument is not a literal')
        return ERRORS[code]
    if name == 'empty':
        return ''
    if name == 'c':
        return '{' + ';'.join(num_list(inner)) + '}'
    if name in ('rf', 'av'):
        return array_value(inner)
    raise Skip('argument helper %s is not modelled' % name)


def scan(text):
    """Yield (offset, matcher, ev call text, expectation text) for single-expression assertions."""
    for m in re.finditer(r'\b(close_tol|close|is_err|is_text)\(\s*ev\("([A-Z][A-Z0-9.]*)",\s*vec!\[', text):
        matcher, fn = m.group(1), m.group(2)
        i, depth, quote_on = m.end(), 1, False
        while i < len(text) and depth:
            ch = text[i]
            if quote_on:
                if ch == '\\':
                    i += 1
                elif ch == '"':
                    quote_on = False
            elif ch == '"':
                quote_on = True
            elif ch == '[':
                depth += 1
            elif ch == ']':
                depth -= 1
            i += 1
        args_text = text[m.end():i - 1]
        rest = text[i:]
        mm = re.match(r'\s*\)\s*,\s*(.*?)\)\s*;', rest, re.S)
        if not mm:
            yield m.start(), matcher, fn, args_text, None
            continue
        yield m.start(), matcher, fn, args_text, mm.group(1).strip()


CONSTS = {}


def tolerance(text):
    t = text.strip()
    if t in CONSTS:
        return CONSTS[t]
    return number(t)[1]


def expectation(matcher, text):
    if text is None:
        raise Skip('assertion spans an unmodelled shape')
    parts = split_args(text)
    if matcher == 'is_err':
        code = parts[0].split('::')[-1]
        if code not in ERRORS:
            raise Skip('error expectation is not a literal')
        return {'kind': 'error', 'code': ERRORS[code]}
    if matcher == 'is_text':
        return {'kind': 'text', 'value': rust_string(parts[0])}
    value = number(parts[0])[1]
    tol = 1e-9 if matcher == 'close' else tolerance(parts[1])
    return {'kind': 'number', 'bits': bits(value), 'relative_tolerance': tol}


def extract(root):
    src = root / 'crates/functions/src'
    commit = subprocess.run(['git', '-C', str(root), 'rev-parse', 'HEAD'], capture_output=True, text=True, check=True).stdout.strip()
    skipped, cases = {}, []
    for path in sorted(src.rglob('*.rs')):
        text = path.read_text(encoding='utf-8')
        if 'ev("' not in text:
            continue
        for m in re.finditer(r'const\s+([A-Z][A-Z0-9_]*)\s*:\s*f64\s*=\s*([0-9.eE_+-]+)\s*;', text):
            CONSTS[m.group(1)] = float(m.group(2).replace('_', ''))
        rel = path.relative_to(root).as_posix()
        for offset, matcher, fn, args_text, expect_text in scan(text):
            line = text.count('\n', 0, offset) + 1
            try:
                args = [arg_text(a) for a in split_args(args_text)]
                expect = expectation(matcher, expect_text)
            except Skip as why:
                skipped[str(why)] = skipped.get(str(why), 0) + 1
                continue
            formula = '=%s(%s)' % (fn, ','.join(args))
            cases.append({'function': fn, 'formula': formula, 'expect': expect, 'source': '%s:%d' % (rel, line)})
    seen = {}
    for case in cases:
        key = hashlib.sha1(case['formula'].encode()).hexdigest()[:10]
        seen[key] = seen.get(key, 0) + 1
        case['id'] = 'gc-%s-%d' % (key, seen[key])
    return commit, cases, skipped


def write_set(commit, cases):
    sha = hashlib.sha256(json.dumps(dict(LAYOUT, at=AT, formula='=1'), sort_keys=True, separators=(',', ':')).encode()).hexdigest()
    out = []
    for c in cases:
        resolved = dict(LAYOUT, at=AT, formula=c['formula'])
        sha = hashlib.sha256(json.dumps(resolved, sort_keys=True, separators=(',', ':'), ensure_ascii=True).encode()).hexdigest()
        out.append({'id': c['id'], 'function': c['function'], 'layout': 'empty', 'at': AT, 'formula': c['formula'], 'layout_sha': sha,
                    'external': {'suite': 'gridcraft', 'source': c['source'], 'commit': commit, 'expect': c['expect']}})
    doc = {'format': 'dnacalc-cell-context/1', 'family': 'gridcraft', 'layouts': {'empty': LAYOUT}, 'cases': out}
    SET.write_text(json.dumps(doc, ensure_ascii=True, indent=1) + '\n')
    return doc


def diff(old, new):
    """New, changed (same id, other expectation or formula) and removed case ids between two sets."""
    old_by = {c['id']: c for c in old}
    new_by = {c['id']: c for c in new}
    added = sorted(set(new_by) - set(old_by))
    removed = sorted(set(old_by) - set(new_by))
    changed = sorted(i for i in set(old_by) & set(new_by) if old_by[i]['external']['expect'] != new_by[i]['external']['expect'])
    return added, changed, removed


def cmd_pull(d):
    if (d / '.git').exists():
        subprocess.run(['git', '-C', str(d), 'pull', '--ff-only'], check=True)
    else:
        d.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(['git', 'clone', '--depth', '1', URL, str(d)], check=True)
    print('gridcraft', subprocess.run(['git', '-C', str(d), 'rev-parse', 'HEAD'], capture_output=True, text=True).stdout.strip())


def cmd_extract(d):
    old = json.loads(SET.read_text())['cases'] if SET.exists() else []
    commit, cases, skipped = extract(d)
    doc = write_set(commit, cases)
    added, changed, removed = diff(old, doc['cases'])
    old_calc = json.loads(SET_CALC.read_text())['cases'] if SET_CALC.exists() else []
    calc_cases, calc_skipped = gridcraft_calc.extract_calc(d)
    calc_doc = gridcraft_calc.to_set(commit, calc_cases)
    SET_CALC.write_text(json.dumps(calc_doc, ensure_ascii=True, indent=1) + '\n')
    c_added, c_changed, c_removed = diff(old_calc, calc_doc['cases'])
    SUITE.mkdir(parents=True, exist_ok=True)
    licence = (d / 'LICENSE-APACHE').exists()
    report = {'suite': 'gridcraft', 'url': URL, 'licence': 'Apache-2.0 OR MIT' if licence else 'unknown', 'commit': commit,
              'cases': len(cases), 'skipped_by_reason': dict(sorted(skipped.items(), key=lambda kv: -kv[1])),
              'new': len(added), 'changed': len(changed), 'removed': len(removed),
              'calc_scenarios': {'cases': len(calc_cases), 'skipped_by_reason': dict(sorted(calc_skipped.items(), key=lambda kv: -kv[1])),
                                 'new': len(c_added), 'changed': len(c_changed), 'removed': len(c_removed)}}
    (SUITE / 'extraction.json').write_text(json.dumps(report, indent=1) + '\n')
    print(json.dumps(report, indent=1))
    for label, ids in (('new', added), ('changed', changed), ('removed', removed)):
        if old and ids:
            print('%s: %s' % (label, ', '.join(ids[:20]) + (' ...' if len(ids) > 20 else '')))
    return report


def cmd_ask(out):
    script = HERE.parent / 'cell-context-ask.py'
    out.mkdir(parents=True, exist_ok=True)
    for family in ('gridcraft', 'gridcraft-calc'):
        subprocess.run([sys.executable, '-I', str(script), '--out', str(out), '--family', family], check=True)


def excel_number(v):
    return struct.unpack('>d', struct.pack('>Q', int(v[2:], 16)))[0]


def differs(expect, answer):
    """True when GridCraft's expectation is not what Excel answered."""
    if answer.startswith('unread:') or answer.startswith('entry:'):
        return None
    if expect['kind'] == 'error':
        return answer != 'error:' + {v: k for k, v in ERRORS.items()}.get(expect['code'], 'code' + expect['code'])
    if expect['kind'] == 'text':
        return answer != 'text:' + expect['value']
    if expect['kind'] == 'logical':
        return answer != 'logical:' + ('True' if expect['value'] else 'False')
    if not answer.startswith('0x'):
        return True
    want, got = excel_number(expect['bits']), excel_number(answer)
    return abs(got - want) > expect['relative_tolerance'] * max(abs(want), 1.0)


# Cases whose Excel answer depends on the asking machine, not on the formula alone: clock, the user's locale, application mode.
CLOCK = {'NOW', 'TODAY', 'INFO'}
LOCALE = {'DOLLAR', 'USDOLLAR', 'FIXED', 'VALUE', 'NUMBERVALUE', 'DATEVALUE', 'TIMEVALUE', 'TEXT'}


def cmd_overlay(answers):
    sections = {}
    for family in ('gridcraft', 'gridcraft-calc'):
        file = answers / (family + '.json')
        if not file.exists():
            continue
        doc = json.loads(file.read_text())
        rows, agree, unread = [], 0, 0
        for case in doc['cases']:
            d = differs(case['external']['expect'], case['answer']['value'])
            if d is None:
                unread += 1
            elif d:
                rows.append({'id': case['id'], 'formula': case['formula'], 'source': case['external']['source'],
                             'gridcraft_expects': case['external']['expect'], 'excel': case['answer']['value'],
                             'depends_on': 'clock or application mode' if case['function'] in CLOCK else
                             'the asking machine\'s locale' if case['function'] in LOCALE else None})
            else:
                agree += 1
        prov = doc['capture_provenance']
        sections[family] = {'commit': doc['cases'][0]['external']['commit'] if doc['cases'] else None,
                            'excel_env_id': prov['env_id'], 'excel_asked_at': prov['timestamp'], 'cases': len(doc['cases']),
                            'gridcraft_agrees_with_excel': agree, 'unanswered': unread, 'differs': len(rows), 'differences': rows}
        print('overlay %s: %d cases, GridCraft agrees with Excel on %d, differs on %d, %d unanswered' % (family, len(doc['cases']), agree, len(rows), unread))
    first = sections['gridcraft']
    overlay = {'suite': 'gridcraft', 'commit': first['commit'], 'excel_env_id': first['excel_env_id'], 'excel_asked_at': first['excel_asked_at'],
               'excel_locale_note': 'asked on a machine whose Excel runs en-ZA (space grouping, R currency): rows with depends_on set are not formula differences',
               **{k: first[k] for k in ('cases', 'gridcraft_agrees_with_excel', 'unanswered', 'differs', 'differences')}}
    if 'gridcraft-calc' in sections:
        overlay['calc_scenarios'] = sections['gridcraft-calc']
    SUITE.mkdir(parents=True, exist_ok=True)
    (SUITE / 'overlay.json').write_text(json.dumps(overlay, indent=1, ensure_ascii=True) + '\n')


def main():
    p = argparse.ArgumentParser()
    p.add_argument('verb', choices=('pull', 'extract', 'ask', 'overlay', 'run'))
    p.add_argument('--dir', type=pathlib.Path, default=DEFAULT_DIR)
    p.add_argument('--out', '--answers', dest='out', type=pathlib.Path, default=pathlib.Path.home() / 'codex-runs' / 'gt1' / 'answers')
    o = p.parse_args()
    if o.verb == 'pull':
        cmd_pull(o.dir)
    elif o.verb == 'extract':
        cmd_extract(o.dir)
    elif o.verb == 'ask':
        cmd_ask(o.out)
    elif o.verb == 'overlay':
        cmd_overlay(o.out)
    else:
        cmd_pull(o.dir)
        cmd_extract(o.dir)
        cmd_ask(o.out)
        cmd_overlay(o.out)


if __name__ == '__main__':
    main()
