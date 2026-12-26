"""Generates crates/calc-doc/src/xlsb/parameters.rs (dc-snz.14): the parameter kinds of the
worksheet functions by function number, and of the future functions by name, from the Ftab
tables of the published MS-XLSB specification (the .docx of v20251113), IF in its worksheet form.
excel-kinds.tsv beside this file then takes the place of a function's kinds where Excel's own files showed more.

    python3 -I make-parameters.py "[MS-XLSB]-251113.docx" > ../../../src/xlsb/parameters.rs
"""
import sys, zipfile, re, json
import xml.etree.ElementTree as ET
W='{http://schemas.openxmlformats.org/wordprocessingml/2006/main}'
z=zipfile.ZipFile(sys.argv[1])
root=ET.fromstring(z.read('word/document.xml'))
def text(el):
    return ' '.join(''.join(t.text or '' for t in p.iter(W+'t')) for p in el.iter(W+'p')).strip()
rows=[]
for tbl in root.iter(W+'tbl'):
    trs=[[text(tc) for tc in tr.findall(W+'tc')] for tr in tbl.iter(W+'tr')]
    flat=' '.join(' | '.join(r) for r in trs)
    # the Ftab table: COUNT at 0x0000 with count-params; the future-function table: _xlfn. rows
    if 'count-params' in flat or any(r and r[0].strip().startswith('_xlfn.') for r in trs):
        rows.extend(trs)
out={}
for cells in rows:
    joined=' | '.join(cells)
    m=re.search(r'([a-z0-9\-\.]+)-params\s*=\s*(.*)', joined)
    if not m and 'takes no parameters' not in joined: continue
    if len(cells)>=3 and re.match(r'0x[0-9A-Fa-f]{4}$', cells[0].strip()):
        key=int(cells[0],16)
        name=cells[1].strip()
        params=' '.join(cells[2:])
    elif len(cells)>=3 and cells[0].strip().startswith('_xlfn.'):
        key=cells[0].strip(); name=cells[1].strip(); params=' '.join(cells[2:])
    else:
        continue
    out[str(key)]={'name':name,'params':re.sub(r'\s+',' ',params)}
FTAB = out
d = FTAB
def grammar(name, text):
    # the worksheet form for IF and any other function with a worksheet variant
    m = re.search(r'([a-z0-9\-\.]+)-worksheet-params\s*=\s*(.*?)(?= If the formula| [a-z0-9\-\.]+-params\s*=|$)', text)
    if not m:
        m = re.search(r'([a-z0-9\-\.]+)-params\s*=\s*(.*?)(?= If the formula| [a-z0-9\-\.]+-params\s*=|$)', text)
    return m.group(2).strip() if m else None
def tokens(g):
    g = g.replace('ref / val', ' X ').replace('ref/val', ' X ')
    return re.findall(r'\d*\*\d*\(|\d+\(|\(|\)|\[|\]|\bval\b|\bref\b|X', g)
def parse(toks, i=0, stop=None):
    items = []
    while i < len(toks):
        t = toks[i]
        if t == stop:
            return items, i + 1
        if t in ('val', 'ref', 'X'):
            items.append(('k', {'val': 'v', 'ref': 'r', 'X': 'x'}[t])); i += 1
        elif t == '[':
            inner, i = parse(toks, i + 1, ']'); items.append(('opt', inner))
        elif t == '(':
            inner, i = parse(toks, i + 1, ')'); items.append(('rep', 1, 1, inner))
        elif t.endswith('('):
            m = re.match(r'(\d*)\*?(\d*)\($', t)
            lo, hi = m.group(1), m.group(2)
            star = '*' in t
            lo = int(lo) if lo else (0 if star else 1)
            hi = int(hi) if hi else (lo if not star else 255)
            inner, i = parse(toks, i + 1, ')'); items.append(('rep', lo, hi, inner))
        else:
            raise ValueError(t)
    return items, i
def flatten(items):
    # returns (prefix, repeat) with every group expanded to its maximum except a final
    # long repeated group, which becomes the repeating tail
    prefix = ''
    for n, item in enumerate(items):
        last = n == len(items) - 1
        if item[0] == 'k':
            prefix += item[1]
        elif item[0] == 'opt':
            p, r = flatten(item[1])
            if r and not last: raise ValueError('inner repeat')
            prefix += p
            if r: return prefix, r
        else:
            _, lo, hi, inner = item
            p, r = flatten(inner)
            if r: raise ValueError('nested repeat')
            if last and hi > 3:
                return prefix, p
            prefix += p * hi
    return prefix, ''
rows = []
bad = []
for key, value in d.items():
    if not key.isdigit() or key == '255': continue
    if 'takes no parameters' in value['params'] and not re.search(r'params\s*=', value['params']):
        rows.append((int(key), value['name'], '', '')); continue
    g = grammar(value['name'], value['params'])
    if g is None: bad.append(key); continue
    try:
        items, _ = parse(tokens(g))
        p, r = flatten(items)
        rows.append((int(key), value['name'], p, r))
    except Exception as e:
        bad.append((key, value['name'], g, str(e)))
rows.sort()
import pathlib
seen = {}
for line in pathlib.Path(__file__).with_name('excel-kinds.tsv').read_text().splitlines():
    if line and not line.startswith('#'):
        name, p, r = line.split('\t')
        seen[name] = (p, r)
rows = [(n, name, *seen.get(name, (p, r))) for n, name, p, r in rows]
print('//! The parameter kinds of the worksheet functions by function number, from the Ftab table of')
print('//! MS-XLSB 2.5.98.10 (v20251113, the `-params` grammar; IF in its worksheet form): `v` a value')
print('//! (`val`), `r` a reference (`ref`), `x` either (`ref / val`). What Excel stores tells more kinds apart')
print('//! (tests/fixtures/dc_5sr/excel-kinds.tsv): `s` one value everywhere; `w` a value, but an array in an array formula, `t` also where a cell takes an array; `a` an array')
print('//! everywhere; `x`, `q` and `y` a reference, and of anything else a value (`q`), an array (`y`), or a')
print('//! value in a cell and an array in an array formula (`x`). An argument past the fixed kinds')
print('//! takes the repeating kinds in turn. Generated by tests/fixtures/dc_5sr/make-parameters.py from the')
print('//! published specification; regenerate rather than edit.')
print('')
print('/// (function number, name, fixed parameter kinds, repeating parameter kinds).')
print('pub(crate) const PARAMETERS: &[(u16, &str, &str, &str)] = &[')
for n, name, p, r in rows:
    print(f'    ({n}, "{name}", "{p}", "{r}"),')
print('];')
future = []
for key, value in d.items():
    if key.isdigit(): continue
    if 'takes no parameters' in value['params'] and not re.search(r'params\s*=', value['params']):
        future.append((key, '', '')); continue
    g = grammar(value['name'], value['params'])
    if g is None: bad.append(key); continue
    try:
        items, _ = parse(tokens(g))
        p, r = flatten(items)
        # A grammar whose fixed kinds run past 64 (LET's name and value pairs) is left out.
        if len(p) <= 64:
            future.append((key, p, r))
        else:
            bad.append((key, 'more than 64 fixed parameters'))
    except Exception as e:
        bad.append((key, g, str(e)))
future.sort()
future = [(name, *seen.get(name, (p, r))) for name, p, r in future]
print('')
print('/// The future functions (MS-XLSB 2.5.98.10, the table of functions a formula calls through a')
print('/// name with Excel\'s `_xlfn.` prefix): (file name, fixed parameter kinds, repeating kinds).')
print('pub(crate) const FUTURE_PARAMETERS: &[(&str, &str, &str)] = &[')
for name, p, r in future:
    print(f'    ("{name}", "{p}", "{r}"),')
print('];')
print(len(rows), len(future), len(bad), file=sys.stderr)
for b in bad[:40]: print(b, file=sys.stderr)
