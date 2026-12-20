#!/usr/bin/env python3
"""Month and weekday names under a number format's locale tag, as Excel writes them (dc-zsn.4).

  python3 tools/xtask-harness/scripts/tagged-names.py ask --out <readings.json>
  python3 tools/xtask-harness/scripts/tagged-names.py write <readings.json>
  python3 tools/xtask-harness/scripts/tagged-names.py merge --out <readings.json> <answers.json>...  (then write it)
  python3 tools/xtask-harness/scripts/tagged-names.py write-hijri <witness.json> <positions.json>
  python3 tools/xtask-harness/scripts/tagged-names.py merge-hijri <answers.json>...

`ask` sends Touchstone sheet cases (tools/excel-service/touchstone/PROTOCOL.md), one per tag: the TEXT of
the first of each month of 2023 and of 1 to 7 January 2023 (a Sunday first) under `[$-<tag>]mmmm`, `mmm`,
`dddd` and `ddd`, and of 6 am and 6 pm under `[$-<tag>]AM/PM`, joined by |. The tags are every LCID with a
primary language 0x01 to 0xFF and a sublanguage 1 to 16, LCID 0, and the BCP 47 forms (`de-AT`) of the LCIDs
Python's locale.windows_locale names. Nothing is computed: each answer is Excel's.

`write` turns the readings into
  crates/calc-func/tests/fixtures/fn5_tagged_names/excel-lcids.tsv (the readings the test checks), and
  crates/calc-func/src/format/tagged_names.rs (the table calc-func reads).
An LCID whose four lists are those of LCID 0 (Excel's fallback to the host's names) is not listed: calc-func
then writes the host's names as well. A BCP 47 tag is listed when its names are its LCID's.

`write-hijri` takes TEXT witnesses for paired short and long names under packed calendar 06 or 17.
The positions file gives the `months` and `weekdays` serials in calendar order and the sampled
`lcids` and an optional `calendar` ID (defaults to 6). The output is the shared
name table and the readbacks for both packed calendars.

`merge-hijri` adds the LCIDs excel-packed-hijri.tsv does not hold, from `cells ask` answers to one
question per LCID and calendar (hijri_merge_probe: the twelve month and seven weekday serials of the
fixture's section under `[$-6<lcid>]` or `[$-17<lcid>]`), and writes tagged_hijri_names.rs again.
"""
import argparse, json, locale, pathlib, struct, sys, time

HERE = pathlib.Path(__file__).resolve()
REPO = HERE.parents[3]
FIXTURE = REPO / 'crates/calc-func/tests/fixtures/fn5_tagged_names/excel-lcids.tsv'
TABLE = REPO / 'crates/calc-func/src/format/tagged_names.rs'
FIELDS = ('mmmm', 'mmm', 'dddd', 'ddd')
ALL = FIELDS + ('AM/PM',)
# The dates as array constants: the sweep's ask1.sh does not send SEQUENCE (a size that can be huge stops
# Excel). The readings before 2026-12-19 were asked with SEQUENCE(12) and SEQUENCE(7), which merge still reads.
MONTHS = 'DATE(2023,{1,2,3,4,5,6,7,8,9,10,11,12},1)'
DAYS = 'DATE(2023,1,{1,2,3,4,5,6,7})'
SEQUENCE_DATES = (('DATE(2023,SEQUENCE(12),1)', MONTHS), ('DATE(2023,1,SEQUENCE(7))', DAYS))


def probe(tag):
    text = lambda dates, code: 'TEXT(%s,"[$-%s]%s")' % (dates, tag, code)
    return '=TEXTJOIN("|",FALSE,%s,%s,%s,%s,%s,%s)' % (text(MONTHS, 'mmmm'), text(MONTHS, 'mmm'), text(DAYS, 'dddd'),
                                                      text(DAYS, 'ddd'), text('0.25', 'AM/PM'), text('0.75', 'AM/PM'))


def as_probe(formula):
    """A probe asked with SEQUENCE, written as probe() writes it."""
    for sequence, constants in SEQUENCE_DATES:
        formula = formula.replace(sequence, constants)
    return formula


def ask(out):
    sys.path.insert(0, str(REPO / 'tools' / 'excel-service'))
    from client import Client, sheet_case
    lcids = [0] + sorted({(sub << 10) | prim for prim in range(1, 0x100) for sub in range(1, 17)})
    bcp47 = sorted({name.replace('_', '-') for name in locale.windows_locale.values()})
    tags = ['%X' % lcid for lcid in lcids] + bcp47
    client = Client(timeout=3600)
    sock = client._socket()
    rows = [[sheet_case([{'name': 'Sheet1', 'cells': {}}], [{'at': 'Sheet1!H10', 'formula': probe(tag)}])] for tag in tags]
    answers, envs = [], set()
    for start in range(0, len(rows), 500):
        pending = sock.submit_rows('_CASE', rows[start:start + 500], priority='bulk')
        reply = pending.result(timeout=3600)
        envs.update(pending.env_ids)
        answers += reply['rows']
    if len(envs) != 1:
        sys.exit('answered by several environments: %s' % sorted(envs))
    readings = {}
    for tag, row in zip(tags, answers):
        probe_answer = row['probes'][0] if row.get('type') == 'sheet_case' else None
        value = probe_answer and probe_answer.get('value') or {}
        if value.get('type') != 'text':
            sys.exit('%s: no text answer: %r' % (tag, row))
        names = value['value'].split('|')
        if len(names) != 40:
            sys.exit('%s: %d names' % (tag, len(names)))
        readings[tag] = {'mmmm': names[0:12], 'mmm': names[12:24], 'dddd': names[24:31], 'ddd': names[31:38],
                         'AM/PM': names[38:40]}
    doc = {'service': 'touchstone/1', 'env_id': envs.pop(), 'timestamp': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
           'script': 'tools/xtask-harness/scripts/tagged-names.py', 'readings': readings}
    pathlib.Path(out).write_text(json.dumps(doc, ensure_ascii=False, indent=0) + '\n', encoding='utf-8')
    print('%d tags, env %s' % (len(readings), doc['env_id']))


def rust_text(s):
    return json.dumps(s, ensure_ascii=False)


def fixture_key(tag):
    """A fixture line's key: a name has a hyphen or a lower-case letter, any other tag is an LCID (written())."""
    return tag if '-' in tag or tag != tag.upper() else '%X' % int(tag, 16)


def fixture_readings():
    """The readings the fixture keeps: every tag it lists, and the fallback LCIDs with LCID 0's names."""
    readings, fallen, head = {}, [], []
    for line in FIXTURE.read_text(encoding='utf-8').splitlines():
        if line.startswith('#'):
            head.append(line)
            continue
        cols = line.split('\t')
        if cols[0] == 'fallback':
            fallen = [fixture_key(tag) for tag in cols[1].split(',') if tag]
            continue
        readings[fixture_key(cols[0])] = dict(zip(ALL, ([name.replace('\\t', '\t') for name in col.split('|')]
                                                         for col in cols[1:])))
    for tag in fallen:
        readings[tag] = readings['0']
    return readings, head


def tag_key(tag):
    """How Excel reads a tag's locale: a name when it is two or three letters, a language (`[$-DE]` is German, while `[$-0DE]`, the
    number 0xDE, writes the host's names; r9 subs*.txt), otherwise a locale number; `None` for a packed calendar or
    the system patterns, which are no name list."""
    if tag.lower().startswith('x-'):
        return None
    if 2 <= len(tag) <= 3 and tag.isalpha() or not all(c in '0123456789abcdefABCDEF' for c in tag):
        return tag if '-' in tag else tag.lower()
    number = int(tag, 16)
    return '%X' % number if number <= 0xFFFF and number & 0xFFFF not in (0xF800, 0xF400) else None


def merge(paths, out):
    """Adds Excel's answers to the probe (cells ask answers files: `=TEXTJOIN` of probe(tag)) to the fixture's
    readings, writes them to `out` as a readings document for `write`, and names each source."""
    readings, head = fixture_readings()
    env = next((line.split('(env ')[1].split(',')[0] for line in head if '(env ' in line), 'unknown')
    date = next((line.split('them, ')[1][:10] for line in head if 'them, ' in line), 'unknown')
    sources = [line[len('# merged: '):] for line in head if line.startswith('# merged: ')]
    added = 0
    for path in paths:
        doc = json.loads(pathlib.Path(path).read_text(encoding='utf-8'))
        build = doc.get('capture_provenance', {}).get('excel_build', 'unknown')
        for case in doc['cases']:
            formula = as_probe(case['formula'])
            tag = formula.split('[$-', 1)[1].split(']', 1)[0] if formula.startswith('=TEXTJOIN') else None
            # The probe, or the probe with more TEXT fields after it (r9 alone*.txt: `[$-F8xx]` and `[$-F4xx]` alone).
            if tag is None or not (formula == probe(tag) or formula.startswith(probe(tag)[:-1] + ',')):
                continue
            key = tag_key(tag)
            value = case['answer']['value']
            if key is None:
                continue
            extra = formula[len(probe(tag)) - 1:].count('TEXT(')
            if not value.startswith('text:') or len(value[5:].split('|')) != 40 + extra:
                sys.exit('%s: %s is not a list of 40 names: %r' % (path, tag, value[:80]))
            names = value[5:].split('|')[:40]
            reading = {'mmmm': names[0:12], 'mmm': names[12:24], 'dddd': names[24:31], 'ddd': names[31:38],
                       'AM/PM': names[38:40]}
            if key in readings and readings[key] != reading:
                sys.exit('%s: %s differs from the reading the fixture keeps' % (path, tag))
            added += key not in readings
            readings[key] = reading
        sources.append('%s (Excel %s, %d cases)' % (pathlib.Path(path).name, build, len(doc['cases'])))
    doc = {'service': 'touchstone/1', 'env_id': env, 'timestamp': date, 'merged': sources,
           'script': 'tools/xtask-harness/scripts/tagged-names.py', 'readings': readings}
    pathlib.Path(out).write_text(json.dumps(doc, ensure_ascii=False, indent=0) + '\n', encoding='utf-8')
    print('%d readings, %d new, from %d files' % (len(readings), added, len(paths)))


def written(lcid):
    """An LCID as a tag writes it: hexadecimal, with a leading 0 when its digits are two or three letters alone, which
    Excel would read as a name (tag_key)."""
    tag = '%X' % lcid
    return '0' + tag if 2 <= len(tag) <= 3 and tag.isalpha() else tag


def is_number(tag):
    """A reading's key is a locale number when it is written as one (`%X`); a name otherwise (see tag_key)."""
    return tag == tag.upper() and all(c in '0123456789ABCDEF' for c in tag)


def name_order(lcid):
    """Which of several LCIDs with a name's lists the name is given: its first country, the other countries, the
    sublanguages past 16, the language alone, then F8xx."""
    sub = lcid >> 10
    return (0 if sub == 1 else 1 if 2 <= sub <= 16 else 2 if 16 < sub < 0x3D else 3 if sub == 0 else 4, lcid)


def write(path):
    doc = json.loads(pathlib.Path(path).read_text(encoding='utf-8'))
    readings = doc['readings']
    fallback = readings['0']
    lcids = sorted(int(tag, 16) for tag in readings if is_number(tag))
    known = [lcid for lcid in lcids if lcid and readings['%X' % lcid] != fallback]
    fallen = [lcid for lcid in lcids if lcid and readings['%X' % lcid] == fallback]
    by_name = {}
    for lcid in known:
        name = locale.windows_locale.get(lcid)
        if name and readings.get(name.replace('_', '-')) == readings['%X' % lcid]:
            by_name[name.replace('_', '-')] = lcid
    # A name the readings hold is given the LCID whose lists it writes; a name that writes the host's names is not
    # listed, and one that writes no LCID's lists has its own (OWN).
    unlisted = []
    for tag in sorted(t for t in readings if not is_number(t) and t not in by_name):
        if readings[tag] == fallback:
            continue
        same = sorted((lcid for lcid in known if readings['%X' % lcid] == readings[tag]), key=name_order)
        if same:
            by_name[tag] = same[0]
        else:
            unlisted.append(tag)
    lists = {}
    for tag in ['%X' % lcid for lcid in known] + unlisted:
        for field in FIELDS:
            lists.setdefault(tuple(readings[tag][field]), len(lists))
    head = ['# dc-zsn.4: month and weekday names under [$-<tag>] as Excel writes them, %s (env %s, en-ZA host), read by' % (
                doc['timestamp'][:10], doc['env_id']),
            '# tools/xtask-harness/scripts/tagged-names.py: TEXT of 1 Jan to 1 Dec 2023 (mmmm, mmm) and 1 to 7 Jan 2023',
            '# (dddd, ddd), 6 am and 6 pm (AM/PM). Lines: tag, then the five lists joined by |. The fallback line lists',
            '# the LCIDs that write what LCID 0 writes (the host\'s names and designators). A tab in a name is written \\t.']
    head += ['# merged: ' + source for source in doc.get('merged', [])]
    lines = head + ['fallback\t' + ','.join(written(lcid) for lcid in fallen)]
    for tag in ['0'] + ['%X' % lcid for lcid in known] + sorted(set(by_name) | set(unlisted)):
        shown = written(int(tag, 16)) if is_number(tag) else tag
        # A tab in a name (Catalan's January under F803 is the whole genitive list joined by tabs) is written \t.
        lines.append('\t'.join([shown] + ['|'.join(readings[tag][field]).replace('\t', '\\t') for field in ALL]))
    FIXTURE.parent.mkdir(parents=True, exist_ok=True)
    FIXTURE.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    rust = ['//! Month and weekday names under a number format\'s locale tag (`[$-407]mmmm`), as Excel 16.0.%s writes them' % '20527',
            '//! under an en-ZA host (dc-zsn.4). Written by tools/xtask-harness/scripts/tagged-names.py from its Touchstone',
            '//! readings (env %s, %s), which tests/fixtures/fn5_tagged_names/excel-lcids.tsv keeps; do not edit by hand.' % (
                doc['env_id'], doc['timestamp'][:10]),
            '//! An LCID that is not listed writes the host\'s names and designators (Excel\'s answer for the LCIDs it does not',
            '//! know).'] + (['//! Merged since (`merge`, the fixture names each file): Excel\'s answers to the same probe in %d files' % len(
                doc['merged']), '//! of sweep280 text/r9: the languages alone (`[$-xx]`, `[$-F8xx]`), sublanguages 0x11 to 0x16, 0x1E and',
                '//! 0x1F, the pseudo-locales and the BCP 47 names without a country; and of text/r13 (2026-12-19, pm1): the',
                '//! sublanguages 0x17 to 0x1D Excel names, and the default-locale numbers: 0x0800 writes the system locale\'s',
                '//! names (en-US where asked), 0x0400 and 0x0C00 the user\'s (the host\'s, en-ZA), 0x1000 and 0x1400',
                '//! the host\'s. Every LCID to 0x7FFF whose language is 0 to 0xFF has been asked: those the fixture does not',
                '//! list, by text/r13 pl1 and va2 (one TEXT of mmm mmmm ddd dddd AM/PM each), write the host\'s names.'] if doc.get('merged') else []) + [
            '',
            '/// The distinct lists of names.',
            '#[rustfmt::skip]',
            'pub(super) const LISTS: [&[&str]; %d] = [' % len(lists)]
    for names in lists:
        rust.append('    &[%s],' % ', '.join(rust_text(n) for n in names))
    rust += ['];', '',
             '/// Each LCID Excel names otherwise than its fallback: its long and short months, then its long and short',
             '/// weekdays (Sunday first), as indexes into [`LISTS`], and its AM and PM designators; in LCID order.',
             '#[rustfmt::skip]',
             'pub(super) const BY_LCID: [(u16, [u16; 4], [&str; 2]); %d] = [' % len(known)]
    for lcid in known:
        r = readings['%X' % lcid]
        rust.append('    (0x%04X, [%s], [%s]),' % (lcid, ', '.join(str(lists[tuple(r[f])]) for f in FIELDS),
                                                 ', '.join(rust_text(x) for x in r['AM/PM'])))
    rust += ['];', '',
             '/// BCP 47 tags (`[$-de-AT]`) whose names Excel writes as its LCID\'s; in tag order.',
             '#[rustfmt::skip]',
             'pub(super) const BY_TAG: [(&str, u16); %d] = [' % len(by_name)]
    for tag in sorted(by_name):
        rust.append('    (%s, 0x%04X),' % (rust_text(tag), by_name[tag]))
    rust.append('];')
    rust += ['',
             '/// Names whose lists are no LCID\'s (`[$-aa]`, `[$-zgh]`): their long and short months, long and short weekdays',
             '/// and designators, as in [`BY_LCID`]; in tag order.',
             '#[rustfmt::skip]',
             'pub(super) const OWN: [(&str, [u16; 4], [&str; 2]); %d] = [' % len(unlisted)]
    for tag in unlisted:
        r = readings[tag]
        rust.append('    (%s, [%s], [%s]),' % (rust_text(tag), ', '.join(str(lists[tuple(r[f])]) for f in FIELDS),
                                             ', '.join(rust_text(x) for x in r['AM/PM'])))
    rust.append('];')
    TABLE.write_text('\n'.join(rust) + '\n', encoding='utf-8')
    print('%d LCIDs named, %d fall back, %d lists, %d BCP 47 tags' % (len(known), len(fallen), len(lists), len(by_name)))
    if unlisted:
        print('names whose lists are no LCID\'s (OWN):', ', '.join(unlisted))


def write_hijri(path, positions_path):
    doc = json.loads(pathlib.Path(path).read_text(encoding='utf-8'))
    positions = json.loads(pathlib.Path(positions_path).read_text(encoding='utf-8'))
    months, weekdays = positions['months'], positions['weekdays']
    calendar = positions.get('calendar', 6)
    if calendar not in (6, 23):
        raise ValueError('expected packed calendar 06 or 17')
    if doc['function'] != 'TEXT' or len(months) != 12 or len(weekdays) != 7:
        raise ValueError('expected TEXT witnesses and serials for twelve months and seven weekdays')

    indexes = {}
    for serials, short, long in ((months, 'mmm', 'mmmm'), (weekdays, 'ddd', 'dddd')):
        for index, serial in enumerate(serials):
            indexes[(f'{short}"|"{long}', serial)] = (short, long, index)
    readings = {
        lcid: {field: [None] * (12 if field.startswith('m') else 7) for field in FIELDS}
        for lcid in positions['lcids']
    }
    for row in doc['witnesses']:
        bits, format_code = row['args']
        tag, _, code = format_code.partition(']')
        packed = int(tag.removeprefix('[$-'), 16)
        serial, = struct.unpack('>d', bytes.fromhex(bits.removeprefix('0x')))
        if packed >> 16 != calendar or not row['expected_bits'].startswith('text:'):
            raise ValueError(f"{row['id']} has no packed Hijri text reading")
        short, long, index = indexes[(code, serial)]
        names = readings[packed & 0xFFFF]
        if names[short][index] is not None:
            raise ValueError(f"{row['id']} duplicates a name reading")
        names[short][index], names[long][index] = row['expected_bits'][5:].split('|')
    if any(name is None for fields in readings.values() for names in fields.values() for name in names):
        raise ValueError('some packed Hijri name readings are missing')

    builds = ', '.join(sorted({reading['excel_build'] for reading in doc['readings']}))
    fixture = [
        f'# dc-zsn.4: packed Hijri month and weekday names from Excel {builds}, via Touchstone.',
        '# Data columns are LCID, long months, short months, long weekdays, short weekdays.',
        'months\t' + ','.join(map(str, months)),
        'weekdays\t' + ','.join(map(str, weekdays)),
    ]
    lists = {}
    tables = {}
    for lcid, names in sorted(readings.items()):
        tables[lcid] = [lists.setdefault(tuple(names[field]), len(lists)) for field in FIELDS]
        fixture.append('\t'.join([f'{lcid:X}'] + ['|'.join(names[field]) for field in FIELDS]))
    fixture_path = FIXTURE.with_name('excel-packed-hijri.tsv')
    separator = '\ncalendar\t17\n'
    base, _, um_al_qura = fixture_path.read_text(encoding='utf-8').rstrip('\n').partition(separator) if fixture_path.exists() else ('', '', '')
    if calendar == 6:
        base = '\n'.join(fixture)
    elif base:
        um_al_qura = '\n'.join(fixture)
    else:
        raise ValueError('write packed calendar 06 before adding calendar 17')
    fixture_path.write_text(base + (separator + um_al_qura if um_al_qura else '') + '\n', encoding='utf-8')
    write_hijri_table(base, um_al_qura, builds)


def hijri_merge_probe(calendar, lcid, months, weekdays):
    """One question for an LCID's names under packed calendar 06 or 17 (Um al-Qura): the twelve months
    as mmm|mmmm and the seven weekdays as ddd|dddd at the section's serials, joined by ~."""
    text = lambda serial, code: 'TEXT(%d,"[$-%X%04X]%s")' % (serial, calendar, lcid, code)
    parts = [text(s, 'mmm""|""mmmm') for s in months] + [text(s, 'ddd""|""dddd') for s in weekdays]
    return '=' + '&"~"&'.join(parts)


def merge_hijri(paths):
    """Adds to excel-packed-hijri.tsv the LCIDs a section (calendar 06, or 17 after `calendar 17`) does
    not hold, from `cells ask` answers to [`hijri_merge_probe`] questions, and writes the table again.
    An LCID a section holds keeps its row."""
    fixture_path = FIXTURE.with_name('excel-packed-hijri.tsv')
    separator = '\ncalendar\t17\n'
    base, _, um_al_qura = fixture_path.read_text(encoding='utf-8').rstrip('\n').partition(separator)
    sections = {6: base.splitlines(), 0x17: um_al_qura.splitlines()}
    serials = {
        calendar: ([int(x) for x in lines[2].split('\t')[1].split(',')], [int(x) for x in lines[3].split('\t')[1].split(',')])
        for calendar, lines in sections.items()
    }
    held = {calendar: {int(line.split('\t')[0], 16) for line in lines[4:]} for calendar, lines in sections.items()}
    rows, builds = {6: {}, 0x17: {}}, set()
    for path in paths:
        doc = json.loads(pathlib.Path(path).read_text(encoding='utf-8'))
        builds.add(doc['capture_provenance']['excel_build'])
        for case in doc['cases']:
            formula, value = case['formula'], case['answer']['value']
            tag = int(formula.split('[$-', 1)[1].split(']', 1)[0], 16)
            calendar, lcid = tag >> 16, tag & 0xFFFF
            if calendar not in sections or formula != hijri_merge_probe(calendar, lcid, *serials[calendar]) or not value.startswith('text:'):
                raise ValueError(f'{path}: {formula[:60]} is no packed Hijri name question with a text answer')
            parts = [part.split('|') for part in value[5:].split('~')]
            if len(parts) != 19 or any(len(part) != 2 for part in parts):
                raise ValueError(f'{path}: {lcid:X} has no 19 name pairs')
            month, day = parts[:12], parts[12:]
            if lcid not in held[calendar]:
                rows[calendar][lcid] = [[p[1] for p in month], [p[0] for p in month], [p[1] for p in day], [p[0] for p in day]]
    note = '; LCIDs it did not hold added from Excel ' + ', '.join(sorted(builds)) + ' (merge-hijri).'
    for calendar, lines in sections.items():
        if not rows[calendar]:
            continue
        added = ['\t'.join([f'{lcid:X}'] + ['|'.join(names) for names in fields]) for lcid, fields in rows[calendar].items()]
        lines[4:] = sorted(lines[4:] + added, key=lambda line: int(line.split('\t')[0], 16))
        if not lines[0].endswith('(merge-hijri).'):
            lines[0] = lines[0].rstrip('.') + note
        print(f'calendar {calendar:X}: {len(added)} LCIDs added')
    base, um_al_qura = '\n'.join(sections[6]), '\n'.join(sections[0x17])
    fixture_path.write_text(base + (separator + um_al_qura if um_al_qura else '') + '\n', encoding='utf-8')
    write_hijri_table(base, um_al_qura, ', '.join(sorted(builds)))


def write_hijri_table(base, um_al_qura, builds):
    def index_section(section, lists):
        tables = {}
        for line in section.splitlines()[4:]:
            tag, *fields = line.split('\t')
            tables[int(tag, 16)] = [lists.setdefault(tuple(field.split('|')), len(lists)) for field in fields]
        return tables

    lists = {}
    base_tables = index_section(base, lists)
    fallback = base_tables[0]
    overrides = {lcid: indexes for lcid, indexes in base_tables.items() if indexes != fallback}
    um_al_qura_tables = index_section(um_al_qura, lists)
    if um_al_qura_tables and um_al_qura_tables[0] != fallback:
        raise ValueError('unexpected difference in the fallback Hijri name lists')
    um_al_qura_overrides = {
        lcid: indexes for lcid, indexes in um_al_qura_tables.items()
        if indexes != base_tables.get(lcid, fallback)
    }

    rust = [
        f'//! Packed Hijri month and weekday names measured on Excel {builds} (dc-zsn.4).',
        '//! Generated by tagged-names.py write-hijri from Touchstone witnesses.',
        '',
        '#[rustfmt::skip]',
        f'pub(super) const LISTS: [&[&str]; {len(lists)}] = [',
    ]
    rust += ['    &[%s],' % ', '.join(rust_text(name) for name in names) for names in lists]
    rust += ['];', '', f'pub(super) const FALLBACK: [u16; 4] = {fallback!r};', '',
             '#[rustfmt::skip]',
             f'pub(super) const BY_LCID: [(u16, [u16; 4]); {len(overrides)}] = [']
    rust += [f'    (0x{lcid:04X}, {indexes!r}),' for lcid, indexes in overrides.items()]
    rust.append('];')
    if um_al_qura_tables:
        rust += [
            '',
            '#[rustfmt::skip]',
            f'pub(super) const UM_AL_QURA_BY_LCID: [(u16, [u16; 4]); {len(um_al_qura_overrides)}] = [',
        ]
        rust += [f'    (0x{lcid:04X}, {indexes!r}),' for lcid, indexes in um_al_qura_overrides.items()]
        rust.append('];')
    TABLE.with_name('tagged_hijri_names.rs').write_text('\n'.join(rust) + '\n', encoding='utf-8')
    print(f'{len(base_tables)} tabular Hijri LCIDs, {len(um_al_qura_tables)} Um Al Qura LCIDs, {len(lists)} distinct lists')


# The month each probe serial of write-calendars stands for, by packed calendar: Hebrew asks the 13
# months of 5784 and the Adar of 5783 (its month 6), the lunisolar calendars the 13 months of lunar
# 2023, Persian the 12 months of 1402 and calendar 0x14 the 12 months of 2023.
CALENDAR_MONTHS = {
    0x08: list(range(1, 14)) + [6],
    0x0E: list(range(1, 14)), 0x0F: list(range(1, 14)), 0x11: list(range(1, 14)),
    0x12: list(range(1, 14)), 0x13: list(range(1, 14)),
    0x14: list(range(1, 13)), 0x16: list(range(1, 13)),
}
HOST_MONTHS = ('Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sept|Oct|Nov|Dec'.split('|'),
               'January|February|March|April|May|June|July|August|September|October|November|December'.split('|'))
HOST_DAYS = ('Sun|Mon|Tue|Wed|Thu|Fri|Sat'.split('|'), 'Sunday|Monday|Tuesday|Wednesday|Thursday|Friday|Saturday'.split('|'))


def write_calendars(paths):
    """`write-calendars` takes `cells ask` answers to one question per LCID and packed calendar (8, 0E,
    0F, 11 to 14, 16): TEXT under [$-<calendar><lcid>] of month serials as mmm|mmmm, of seven
    Sunday-first days as ddd|dddd and of 6 am and 6 pm as AM/PM, joined by ~. It writes every answer to
    excel-packed-calendars.tsv and the table calc-func reads to tagged_calendar_names.rs. A list that is
    the en-ZA host's names by month number is written as the host's (HOST, or HOST_WITHOUT_THIRTEENTH when
    month 13 writes nothing)."""
    import re
    sections, builds = {}, set()
    for path in paths:
        doc = json.loads(pathlib.Path(path).read_text(encoding='utf-8'))
        builds.add(doc['capture_provenance']['excel_build'])
        for case in doc['cases']:
            formula, value = case['formula'], case['answer']['value']
            tag = int(formula.split('[$-', 1)[1].split(']', 1)[0], 16)
            calendar, lcid = tag >> 16, tag & 0xFFFF
            serials = re.findall(r'TEXT\(([\d.]+),"\[\$-', formula)
            months = CALENDAR_MONTHS[calendar]
            if not value.startswith('text:') or len(serials) != len(months) + 9:
                raise ValueError(f'{path}: {formula[:60]} is no packed calendar name question with a text answer')
            parts = value[5:].split('~')
            pairs = [part.split('|') for part in parts[:-1]]
            if len(pairs) != len(months) + 7 or any(len(pair) != 2 for pair in pairs) or len(parts[-1].split('|')) != 2:
                raise ValueError(f'{path}: {lcid:X} has no name pairs for calendar {calendar:X}')
            month, day = pairs[:len(months)], pairs[len(months):]
            section = sections.setdefault(calendar, {'months': serials[:len(months)], 'weekdays': serials[len(months):-2], 'rows': {}})
            section['rows'][lcid] = ([p[1] for p in month], [p[0] for p in month], [p[1] for p in day], [p[0] for p in day], parts[-1])
    lines = [f'# Packed calendar month and weekday names, one row per LCID, from Excel {", ".join(sorted(builds))} (write-calendars).',
             '# Data columns are LCID, long months, short months, long weekdays, short weekdays, AM|PM.']
    for calendar, section in sorted(sections.items()):
        lines += [f'calendar\t{calendar:X}', 'months\t' + ','.join(section['months']), 'weekdays\t' + ','.join(section['weekdays'])]
        lines += ['\t'.join([f'{lcid:X}'] + ['|'.join(field) for field in fields[:4]] + [fields[4]]) for lcid, fields in sorted(section['rows'].items())]
    FIXTURE.with_name('excel-packed-calendars.tsv').write_text('\n'.join(lines) + '\n', encoding='utf-8')

    lists = {}
    def index(names, host_lists, keys):
        for host, without_thirteenth in ((host_lists, True), (host_lists, False)):
            if keys is None:
                if names == host:
                    return 'HOST'
            elif all(name == (('' if without_thirteenth else host[11]) if key == 13 else host[key - 1]) for name, key in zip(names, keys)):
                return 'HOST_WITHOUT_THIRTEENTH' if without_thirteenth and 13 in keys else 'HOST'
        return str(lists.setdefault(tuple(names), len(lists)))
    tables, known = [], set()
    for calendar, section in sorted(sections.items()):
        keys = CALENDAR_MONTHS[calendar]
        entries = {}
        for lcid, (months_long, months_short, days_long, days_short, _) in section['rows'].items():
            known.add(lcid)
            entries[lcid] = (index(months_long, HOST_MONTHS[1], keys), index(months_short, HOST_MONTHS[0], keys),
                             index(days_long, HOST_DAYS[1], None), index(days_short, HOST_DAYS[0], None))
        counts = {}
        for entry in entries.values():
            counts[entry] = counts.get(entry, 0) + 1
        default = max(counts, key=counts.get)
        tables.append((calendar, default, entries[0], {lcid: entry for lcid, entry in sorted(entries.items()) if entry != default}))
    fmt = lambda entry: '[' + ', '.join(entry) + ']'
    rust = [f'//! Packed calendar month and weekday names measured on Excel {", ".join(sorted(builds))}.',
            '//! Generated by tagged-names.py write-calendars from sweep280 text/r11 nm and text/r13 cal1, cal2 answers.', '',
            'pub(super) const HOST: u16 = u16::MAX;', 'pub(super) const HOST_WITHOUT_THIRTEENTH: u16 = u16::MAX - 1;', '',
            '#[rustfmt::skip]', f'pub(super) const LISTS: [&[&str]; {len(lists)}] = [']
    rust += ['    &[%s],' % ', '.join(rust_text(name) for name in names) for names in lists]
    rust += ['];', '', '/// Every LCID Excel was asked under each calendar; any other writes what LCID 0 writes (names.rs, packed_calendar_lists).', '#[rustfmt::skip]',
             f'pub(super) const KNOWN: [u16; {len(known)}] = [']
    known = sorted(known)
    rust += ['    ' + ', '.join(f'0x{lcid:04X}' for lcid in known[at:at + 12]) + ',' for at in range(0, len(known), 12)]
    rust += ['];', '', '/// By packed calendar: the lists most LCIDs write, and those of every other LCID.', '#[rustfmt::skip]',
             f'pub(super) const CALENDARS: [(u8, [u16; 4], &[(u16, [u16; 4])]); {len(tables)}] = [']
    for calendar, default, _, overrides in tables:
        rust.append(f'    (0x{calendar:02X}, {fmt(default)}, &[')
        rust += [f'        (0x{lcid:04X}, {fmt(entry)}),' for lcid, entry in overrides.items()]
        rust.append('    ]),')
    rust.append('];')
    TABLE.with_name('tagged_calendar_names.rs').write_text('\n'.join(rust) + '\n', encoding='utf-8')
    print(f'{len(tables)} calendars, {len(known)} LCIDs, {len(lists)} distinct lists')


def main():
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest='command', required=True)
    a = sub.add_parser('ask'); a.add_argument('--out', required=True)
    w = sub.add_parser('write'); w.add_argument('readings')
    m = sub.add_parser('merge'); m.add_argument('--out', required=True); m.add_argument('answers', nargs='+')
    h = sub.add_parser('write-hijri')
    h.add_argument('witnesses')
    h.add_argument('positions')
    mh = sub.add_parser('merge-hijri'); mh.add_argument('answers', nargs='+')
    wc = sub.add_parser('write-calendars'); wc.add_argument('answers', nargs='+')
    args = parser.parse_args()
    if args.command == 'ask':
        ask(args.out)
    elif args.command == 'write':
        write(args.readings)
    elif args.command == 'merge':
        merge(args.answers, args.out)
    elif args.command == 'merge-hijri':
        merge_hijri(args.answers)
    elif args.command == 'write-calendars':
        write_calendars(args.answers)
    else:
        write_hijri(args.witnesses, args.positions)


if __name__ == '__main__':
    main()
