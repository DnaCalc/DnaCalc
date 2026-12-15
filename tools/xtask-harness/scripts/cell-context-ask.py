#!/usr/bin/env python3
"""Excel's answers to cell-context case sets (dc-483v), asked as Touchstone sheet cases (dc-wi2wu).

  python3 tools/xtask-harness/scripts/cell-context-ask.py --out <dir> [--family F] [--per-request 200]
      [--priority bulk|interactive]

Each case of tools/xtask-harness/cell-context/<family>.json becomes one sheet case (function "_CASE",
token L; tools/excel-service/touchstone/PROTOCOL.md): its layout's sheets, cells and names, and one probe,
the case's formula at its cell. The worker builds each distinct layout once per batch and asks the cases
on it one after another, so the cases of a layout are sent together. The answered set is written as
<out>/<family>.json in the form `cargo xtask cells judge` reads (readings/cell-context/ of the evidence
repository): each case with "answer" {"value", "spill"} in the witness form, as
tools/excel-session/cell-context-job.ps1 wrote it; an entry Excel refused is "entry:refused" (its message
in "entry_error" beside the answer) and a layout whose constants did not read back is
"unread:input-changed". capture_provenance records the environment id, Excel's NOW() before and after
(same environment), and the user culture and separators from the worker environment or an
attestation file (migration/evidence/*touchstone*-en-za.json) for older workers.
"""
import argparse, concurrent.futures, glob, json, pathlib, struct, sys, time

HERE = pathlib.Path(__file__).resolve()
REPO = HERE.parents[3]
sys.path.insert(0, str(REPO / 'tools' / 'excel-service'))
from client import Client, sheet_case, formula  # noqa: E402

CODES = {'Null': '#NULL!', 'Div0': '#DIV/0!', 'Value': '#VALUE!', 'Ref': '#REF!', 'Name': '#NAME?', 'Num': '#NUM!', 'NA': '#N/A'}
NAMES = {'#NULL!': 'Null', '#DIV/0!': 'Div0', '#VALUE!': 'Value', '#REF!': 'Ref', '#NAME?': 'Name', '#NUM!': 'Num',
         '#N/A': 'NA', '#GETTING_DATA': 'GettingData', '#SPILL!': 'Spill', '#CONNECT!': 'Connect', '#BLOCKED!': 'Blocked',
         '#UNKNOWN!': 'Unknown', '#FIELD!': 'Field', '#CALC!': 'Calc', '#BUSY!': 'Busy'}


def typed_cell(text):
    if text.startswith('='):
        return formula(text)
    if text.startswith('0x') and len(text) == 18:
        return {'type': 'number', 'bits': text[2:].lower()}
    if text.startswith('text:'):
        return {'type': 'text', 'value': text[5:]}
    if text in ('logical:true', 'logical:True'):
        return {'type': 'boolean', 'value': True}
    if text in ('logical:false', 'logical:False'):
        return {'type': 'boolean', 'value': False}
    if text.startswith('error:') and text[6:] in CODES:
        return {'type': 'error', 'code': CODES[text[6:]]}
    raise ValueError('not a witness-form cell: %r' % text)


def form(value):
    kind = value['type']
    if kind == 'number':
        return '0x' + value['bits'].lower()
    if kind == 'text':
        return 'text:' + value['value']
    if kind == 'boolean':
        return 'logical:' + ('True' if value['value'] else 'False')
    if kind == 'error':
        return 'error:' + NAMES.get(value['code'], 'code' + value['code'])
    if kind == 'blank':
        return 'blank'
    return 'unread:' + kind


def layout_cells(sheet):
    """Use the declared entry order for competing spills, even after sorting JSON keys."""
    cells = sheet.get('cells') or {}
    order = sheet.get('cell_order', list(cells))
    if (not isinstance(order, list) or len(order) != len(cells)
            or not all(isinstance(a, str) for a in order) or set(order) != cells.keys()):
        raise ValueError(f"{sheet['name']}: cell_order must list every cell exactly once")
    return {a: typed_cell(cells[a]) for a in order}


def to_case(set_, case):
    layout = set_['layouts'][case['layout']] if 'layout' in case else case
    sheets = [{'name': s['name'], 'cells': layout_cells(s),
               'hidden_rows': s.get('hidden_rows') or [], 'hidden_columns': s.get('hidden_columns') or []}
              for s in layout['sheets']]
    return sheet_case(sheets, [{'at': case['at'], 'formula': case['formula']}], layout.get('names') or {})


def answer_of(row):
    if row['type'] == 'unread':
        return {'value': 'unread:input-changed', 'spill': None}, None
    if row['type'] != 'sheet_case':
        return {'value': 'unread:' + row['type'], 'spill': None}, None
    probe = row['probes'][0]
    if probe.get('type') == 'refused':
        return {'value': 'entry:refused', 'spill': None}, probe['detail']
    spill = probe['spill']
    if spill is not None and spill.get('type') == 'unread':
        return {'value': 'unread:' + spill['reason'], 'spill': None}, None
    rows = None
    if spill is not None and spill['rows'] * spill['cols'] > 1:
        rows = [[form(v) for v in r] for r in spill['values']]
    return {'value': form(probe['value']), 'spill': rows}, None


def attested(env_id):
    for path in sorted(glob.glob(str(REPO / 'migration' / 'evidence' / '*touchstone*en-za.json'))):
        doc = json.load(open(path))
        if doc.get('env_id') == env_id and doc.get('service') == 'touchstone/1':
            return path[len(str(REPO)) + 1:], doc['profile']
    return None, None


def culture_settings(env_id, envs):
    env = envs.get(env_id, {}).get('env', {})
    international = env.get('international') or {}
    culture = env.get('user_culture')
    decimal = international.get('xlDecimalSeparator')
    thousands = international.get('xlThousandsSeparator')
    if all(isinstance(value, str) for value in (culture, decimal, thousands)):
        evidence = 'Touchstone worker environment ' + env_id
    else:
        evidence, profile = attested(env_id)
        if profile is None:
            return {}
        culture = profile['locale']
        decimal = profile['decimal_separator']
        thousands = profile['thousands_separator']
    return {'user_culture': culture, 'international_decimal_separator': decimal,
            'international_thousands_separator': thousands, 'culture_evidence': evidence}


def clock(client):
    reply = client.ask('NOW', [[]])
    row = reply['rows'][0]
    return reply.get('env_id'), row['bits'] if row.get('type') == 'number' else None


def column_page(probe, count):
    """WRAPROWS of at most 64 cells has no padding. One cell reads as a scalar."""
    page = probe.get('spill')
    if page is None and count == 1:
        values = [form(probe['value'])]
    else:
        rows, cols = (count + 63) // 64, min(count, 64)
        if (not page or page['type'] != 'array' or page['cols'] != cols or page['rows'] != rows
                or len(page['values']) != rows or any(len(r) != cols for r in page['values'])):
            return None
        values = [form(v) for row in page['values'] for v in row]
        if any(v != 'error:NA' for v in values[count:]):
            return None
    if any(v.startswith('unread:') for v in values):
        return None
    return [[v] for v in values[:count]]


def read_column(client, set_, case, env_id, priority):
    """Read an oversized deterministic column in 64 by 64 pages (dc-mlhgn).

    The generator opts in only layouts with J1:J2 and the WRAPROWS destinations
    clear of both the spill and its inputs. Keep the formula at its original
    address. Every request checks the actual dimensions before accepting cells.
    """
    count = case['page_column']
    sheet, anchor = case['at'].split('!')
    layout = to_case(set_, case)['value']
    source, = layout['sheets']
    if (source['name'] != sheet or anchor not in ('A1', 'XFD1') or anchor in source['cells']
            or not 64 < count <= 1048576):
        raise ValueError(f"{case['id']}: invalid column read layout")
    source['cells'][anchor] = formula(case['formula'])
    column = anchor[:-1]
    cells, trace = [], []
    # Two dimension probes and up to eight disjoint pages per sheet case.
    for start in range(0, count, 8 * 4096):
        probes = [{'at': f'{sheet}!J1', 'formula': f'=ROWS({anchor}#)'},
                  {'at': f'{sheet}!J2', 'formula': f'=COLUMNS({anchor}#)'}]
        for i in range(start, min(count, start + 8 * 4096), 4096):
            last = min(count, i + 4096)
            probes.append({'at': f'{sheet}!L{len(probes) * 65}',
                           'formula': f'=WRAPROWS({column}{i + 1}:{column}{last},64)'})
        request = sheet_case([source], probes, layout['names'])
        reply = client.ask('_CASE', [[request]], priority=priority)
        row, = reply['rows']
        answers = row.get('probes', [])
        if (reply['env_id'] != env_id or row['type'] != 'sheet_case' or len(answers) != len(probes)
                or any(p.get('type') == 'refused' for p in answers)):
            return None
        trace.append({'timestamp': reply['timestamp'], 'id': reply['id'], 'first_row': start + 1})
        for probe, size in zip(answers[:2], (count, 1)):
            if form(probe['value']) != '0x' + struct.pack('>d', size).hex():
                return None
        for probe in answers[2:]:
            page = column_page(probe, min(4096, count - len(cells)))
            if page is None:
                return None
            cells.extend(page)
    if len(cells) != count:
        return None
    return {'value': cells[0][0], 'spill': cells}, trace


def ask_family(client, path, out, per_request, priority='bulk'):
    set_ = json.load(open(path))
    order = sorted(range(len(set_['cases'])), key=lambda i: (set_['cases'][i].get('layout', ''), i))
    chunks = [order[i:i + per_request] for i in range(0, len(order), per_request)]
    env_before, clock_before = clock(client)
    started = time.monotonic()
    sock = client._socket()
    futures = [(chunk, sock.submit_rows('_CASE', [[to_case(set_, set_['cases'][i])] for i in chunk], priority=priority))
               for chunk in chunks]
    answers, envs = {}, set()
    for chunk, pending in futures:
        reply = pending.result(timeout=client.timeout)
        envs.update(pending.env_ids)
        for i, row in zip(chunk, reply['rows']):
            answers[i] = answer_of(row)
    if len(envs) != 1:
        raise SystemExit('%s: answered by several environments %s' % (path, sorted(envs)))
    env_id = envs.pop()
    cases = []
    for i, case in enumerate(set_['cases']):
        answer, error = answers[i]
        copy = dict(case)
        copy['answer'] = answer
        if 'page_column' in case and answer['value'] == 'unread:spill-larger-than-the-bound':
            observed = read_column(client, set_, case, env_id, priority)
            if observed is not None:
                copy['answer'], trace = observed
                copy['supplemental_capture'] = {'original': answer, 'method': 'ROWS, COLUMNS and WRAPROWS', 'trace': trace}
        if error is not None:
            copy['entry_error'] = error
        cases.append(copy)
    seconds = time.monotonic() - started
    env_after, clock_after = clock(client)
    settings = culture_settings(env_id, sock.envs)
    if env_before == env_id == env_after and clock_before and clock_after:
        settings.update({'calculation_clock': clock_before, 'calculation_clock_after': clock_after})
    doc = {'format': set_['format'], 'family': set_['family'], 'layouts': set_.get('layouts', {}), 'cases': cases,
           'capture_provenance': {'service': 'touchstone/1', 'env_id': env_id, 'request': 'sheet cases (_CASE, token L)',
                                  'calculation_settings': settings, 'cases_per_second': round(len(cases) / seconds, 1),
                                  'script': 'DnaCalc tools/xtask-harness/scripts/cell-context-ask.py',
                                  'timestamp': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())}}
    target = out / (set_['family'] + '.json')
    target.write_text(json.dumps(doc, ensure_ascii=True, indent=1) + '\n')
    refused = sum(1 for c in cases if c['answer']['value'] == 'entry:refused')
    unread = sum(1 for c in cases if c['answer']['value'].startswith('unread:'))
    return '%s: %d cases in %.1f s (%.0f cases/s), env %s, %d entries refused, %d unread' % (
        set_['family'], len(cases), seconds, len(cases) / seconds, env_id, refused, unread)


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--out', type=pathlib.Path, required=True)
    p.add_argument('--family')
    p.add_argument('--per-request', type=int, default=200)
    p.add_argument('--priority', choices=('bulk', 'interactive'), default='bulk')
    o = p.parse_args()
    o.out.mkdir(parents=True, exist_ok=True)
    client = Client(transport='socket', timeout=900)
    for path in sorted(glob.glob(str(REPO / 'tools' / 'xtask-harness' / 'cell-context' / '*.json'))):
        if o.family and pathlib.Path(path).stem != o.family:
            continue
        print(ask_family(client, path, o.out, o.per_request, o.priority), flush=True)


if __name__ == '__main__':
    main()
