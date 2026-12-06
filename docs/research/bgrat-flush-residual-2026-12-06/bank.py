"""Write WitnessSet JSON files of rows where the engine differed from Excel (lane fbl5)."""
import json, datetime, os
OUT = '/home/koderbot/codex-runs/fbl5/bank-rows'
def arg(a):
    if isinstance(a, bool): return a
    return '0x' + a
def write(name, function, source, rows, note):
    """rows: list of (args list [hex or bool], excel hex or 'e:...', engine-before hex)"""
    seen = set(); wit = []
    for args, xl, before in rows:
        key = tuple(args)
        if key in seen or xl == before: continue
        seen.add(key)
        exp = ('0x' + xl) if not xl.startswith('e:') else 'error:' + {'#NUM!': 'Num', '#DIV/0!': 'Div0', '#VALUE!': 'Value', '#N/A': 'NA'}[xl[2:]]
        w = {'id': 'fbl5-%s-%04d' % (name, len(wit) + 1), 'args': [arg(a) for a in args], 'expected_bits': exp, 'reading': 'r0'}
        if before is not None:
            w['calc_func_before'] = ('0x' + before) if not before.startswith('E:') else 'fault:' + before[2:]
        wit.append(w)
    doc = {'format': 'dnacalc-witness-set/1', 'function': function, 'selection': note,
           'readings': [{'id': 'r0', 'excel_build': '16.0.20625.20142', 'cpu': 'AMD Ryzen 7 4800H with Radeon Graphics (AMD64 Family 23 Model 96 Stepping 1)',
                         'bitness': '64-bit', 'platform': 'Windows', 'source': 'Touchstone ' + source, 'lane': 'fbl5',
                         'timestamp': datetime.datetime.now(datetime.timezone.utc).isoformat(), 'env_id': '00851215b6f4'}],
           'witnesses': wit}
    path = os.path.join(OUT, name + '.json')
    json.dump(doc, open(path, 'w'), indent=1)
    print(path, len(wit))
