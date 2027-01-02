"""Loose ends across DNA Calc: one page, once a day.

    py -3 tools/housekeeping/housekeeping.py            # from the repository root
    py -3 tools/housekeeping/housekeeping.py --all      # every item, not the first three of each check

Three parts, in the order to use them:
1. The checks below. They only look, and change nothing but the history line
   (../codex-runs/housekeeping.tsv). Fix the first items before starting new work; an item listed
   three mornings running is that day's first job.
2. One area a day looked at with fresh eyes (WALKS), for what no check can see.
3. A few old beads picked by the date: still true? Close, fix or sharpen each.

Each check names the slip it exists for. When something new slips, ask which check would have
caught it and change that one; drop a check that stays quiet for two months. Nothing here gates a
commit or a build.
"""
import collections, csv, datetime, glob, json, os, random, re, socket, ssl, subprocess, sys, time, urllib.request

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
HISTORY = os.path.abspath(os.path.join(ROOT, '..', 'codex-runs', 'housekeeping.tsv'))
NOW = datetime.datetime.now(datetime.timezone.utc)
GOOD_BEFORE_FIRST_GREEN = 'd1a8e99ee'  # 21 Dec 2026: all built, 6,889 passed; its one red target (dna-calc) was deleted since
HOSTS = {'dna-firehorse': True, 'dna-koderbot': False}  # True: the function fuzzer runs there
PAGES = {'/': 10, '/status': 10}  # dnacalc.com pages and how many days old each may be
WALKS = [  # Monday first
    'Functions: take three at random and follow each number on their status page back to its evidence.',
    'Macros and forms: run two workbooks with macros from start to finish, as their author would.',
    'Files and grid: open, edit, save and reopen two workbooks, beside Excel.',
    'Add-ins: install one XLL, one Office.js add-in and one .xlam, and use each for five minutes.',
    # 24 Dec: the Views page said "Not yet built" of four views that had been open in the live app for weeks
    'What people see: the website (open the app beside every "not yet built"), the handbook, the download, the install and the first five minutes.',
    'Tracker: twenty beads at random instead of five.',
    'Hosts, backups and schedules: restore one thing from a backup; see that each scheduled job really ran.',
]


def age(stamp):
    """Days since an ISO date or time, as a float."""
    t = datetime.datetime.fromisoformat(stamp.replace('Z', '+00:00')[:32])
    return (NOW - (t if t.tzinfo else t.replace(tzinfo=datetime.timezone.utc))).total_seconds() / 86400


def run(*args, stdin=None, timeout=240):
    try:  # 20 Dec: a host busy with its nightly scan took over 4 minutes and the whole page crashed
        p = subprocess.run(args, input=stdin, capture_output=True, text=True, encoding='utf-8', errors='replace', timeout=timeout)
    except subprocess.TimeoutExpired:
        return ''
    return p.stdout if p.returncode == 0 else ''


def age_of(path):
    return (time.time() - os.path.getmtime(path)) / 86400


def day(days):
    return f'{max(days * 24, 0):.0f} h' if days < 1 else f'{days:.0f} day{"s" if round(days) != 1 else ""}'


# Runs on each Linux host. Clones count only when idle for a day, so a working lane is never listed.
# 23 Dec 2026: three of three messages for the owner said "Nothing to decide", so that one is no message.
FOR_OWNER = r'^#+ *For the owner[: ]*\n(?![\s*-]*Nothing (to decide|for the owner)\b)'
PROBE = r'''
import csv, glob, json, os, re, subprocess, sys, time, collections
H =os.path.expanduser('~'); out = {'clones': [], 'fuzz': None}
def git(d, *a):  # 16 Dec: a plain git status rewrites .git/index, so a clone we looked at counted as used and vanished every other day
    return subprocess.run(['git', '--no-optional-locks', '-C', d, *a], capture_output=True, text=True, errors='replace').stdout
for g in glob.glob(H + '/projects/DnaCalc/*/.git'):
    d = os.path.dirname(g)
    if time.time() - max(os.path.getmtime(f) for f in (g, g + '/index', g + '/HEAD') if os.path.exists(f)) < 86400: continue
    dirty = sum(1 for x in git(d, 'status', '--porcelain', '-uno').splitlines())
    ahead = git(d, 'rev-list', '--count', '@{u}..HEAD').strip() or '0'
    stash = len(git(d, 'stash', 'list').splitlines())
    if dirty or int(ahead) or stash: out['clones'].append([os.path.basename(d), dirty, int(ahead), stash, git(d, 'rev-parse', 'HEAD').strip()])
out['lanes'] = []; out['windows'] = 0; out['unread'] = []; out['owner'] = []
alive = ''
for p in glob.glob('/proc/[0-9]*/cmdline') + glob.glob('/proc/[0-9]*/cwd'):
    try: alive += os.readlink(p) if p.endswith('cwd') else open(p, errors='replace').read()
    except OSError: pass
mtime = lambda p: os.path.getmtime(p) if os.path.exists(p) else 0
briefs = ''.join(open(p, errors='replace').read() for n in ('brief', 'inbox') for p in glob.glob(H + '/codex-runs/*/' + n + '.md'))
for d in glob.glob(H + '/codex-runs/*/'):
    lane = os.path.basename(d[:-1]); log = max(mtime(d + 'stream.jsonl'), mtime(d + 'loop.log'))
    if not log or time.time() - log > 7 * 86400: continue
    note = []
    if mtime(d + 'inbox.md') > log + 60 and '/' + lane not in alive: note.append('was sent instructions after it stopped')
    ask = mtime(d + 'RUN-ON-WINDOWS.txt')
    # 15 Dec: Excel's answers for par1's 65 macros came 37 minutes after it ended and sat unread for 4 days
    back = max([mtime(x) for x in glob.glob(d + 'windows-answers/*')] or [0])
    if back > max(log, mtime(d + 'report.md')) + 60 and '/' + lane not in alive and lane + '/windows-answers' not in briefs: out['unread'].append(lane)
    if ask > mtime(d + 'windows-answers') and 86400 < time.time() - ask < 7 * 86400: out['windows'] += 1  # 12 Dec: 231 of 249 were older asks
    for f in glob.glob(d + 'for-*.md'):
        if mtime(f) > max(mtime(d + 'inbox.md'), time.time() - 7 * 86400) and time.time() - mtime(f) > 86400 / 2: note.append('left ' + os.path.basename(f) + ' for another lane')
    if time.time() - mtime(d + 'report.md') < 2 * 86400 and re.search(FOR_OWNER, open(d + 'report.md', errors='replace').read(), re.M | re.I): out['owner'].append(lane)
    if note: out['lanes'].append([lane, (time.time() - max(log, ask)) / 86400, note])
for q in ('queue', 'hqueue'):
    f = H + '/codex-runs/' + q + '.txt'
    work = open(f).read().split() if mtime(f) else []
    if work and q + '.sh' not in alive:
        out['lanes'].append([q, (time.time() - mtime(f)) / 86400, [work[0] + ' waits in it and it is ' + ('stopped on purpose' if mtime(f[:-3] + 'stop') else 'not running')]])
# 27 Dec: log rotation on dna-firehorse had failed every night since 14 October, and an updater most nights since 20 October
units = lambda *a: subprocess.run(['systemctl', *a, '--no-legend', '--plain', '--no-pager'], capture_output=True, text=True).stdout
out['failed'] = [u for who in ([], ['--user']) for u in re.findall(r'^(\S+)\.service', units(*who, 'list-units', '--state=failed'), re.M)
                 if u + '.timer' in units(*who, 'list-timers', '--all')]
s = os.statvfs('/'); out['free_gb'] = s.f_bavail * s.f_frsize / 1e9
out['nightly'] = (open(H + '/nightly-build/nights.tsv').read().rstrip().splitlines() or [''])[-1].split('\t') if mtime(H + '/nightly-build/nights.tsv') else None
out['green'] = ([l.split('\t') for l in open(H + '/nightly-build/nights.tsv').read().splitlines() if l.split('\t')[2:3] == ['green']] or [None])[-1] if mtime(H + '/nightly-build/nights.tsv') else None
out['late'] = {}
if mtime(H + '/nightly-build/nights.tsv'):  # the newest answer of each step after the tests, whatever run it came from
    rows = [l.split('\t') for l in open(H + '/nightly-build/nights.tsv').read().splitlines()]
    for i, step in ((9, 'calcvba'), (10, 'libraries'), (11, 'addins'), (12, 'differences')):
        out['late'][step] = ([[r[0], r[i][:160]] for r in rows[1:] if r[i:i + 1] and r[i] not in ('', '-')] or [None])[-1]
    # 29 Dec: a comparison that starts empties this folder, so one that failed read as "20816 days ago"
    out['compared'] = (time.time() - mtime(H + '/nightly-build/measured/pin')) / 86400 if mtime(H + '/nightly-build/measured/pin') else None
out['published'] = ([l.split('\t')[0] for l in open(H + '/nightly-build/nights.tsv').read().splitlines() if l.split('\t')[8:9] and l.split('\t')[8][:2] == '20'] or [''])[-1] if mtime(H + '/nightly-build/nights.tsv') else ''
if FUZZ:
    D = H + '/function-fuzzer/'  # the program: cargo xtask fuzz smart, docs/design/function-fuzzer.md
    lines = lambda f: [json.loads(x) for x in open(D + f, errors='replace') if x.endswith('}\n')] if mtime(D + f) else []
    week = time.strftime('%Y-%m-%d', time.gmtime(time.time() - 3 * 86400)); F = {}; visits = lines('visits.jsonl')
    for v in visits:
        if v['at'] >= week: f = F.setdefault(v['function'], [0, 0]); f[0] += v['asked']; f[1] += v['unread']
    left = [[f['function'], f['found'], f['case'][:90], f['formula'], f['cells']] for f in lines('findings.jsonl') if f['property'] == 'same answer as Excel']
    out['fuzz'] = {'functions': F, 'left': left, 'newest': visits[-1]['at'] if visits else '', 'engine': visits[-1]['engine'] if visits else '',
                   'stopped': [x for x in ('PAUSE',) if os.path.exists(D + x)]}
print(json.dumps(out))
'''


def probe(host, fuzz):
    text = run('ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=15', host, 'python3 -',
               stdin=f'FUZZ = {fuzz}; FOR_OWNER = {FOR_OWNER!r}\n' + PROBE)
    return json.loads(text) if text.strip() else None


def beads():
    with open(os.path.join(ROOT, '.beads', 'issues.jsonl'), encoding='utf-8') as f:
        return [json.loads(x) for x in f if x.strip()]


def check_tests(hosts, open_beads):
    """A case the fuzzer could not put to Excel is not a test. From 24 November to 10 December 2026
    it counted 120,126 of them in a column nobody read."""
    for h in hosts.values():
        s = h and h['fuzz']
        if not s:
            continue
        asked, missed = (sum(f[i] for f in s['functions'].values()) for i in (0, 1))
        if asked and missed > asked / 100:
            yield 99, f'{missed:,} of the last {asked:,} fuzzer cases gave no comparison with Excel'
        for name, (n, bad) in sorted(s['functions'].items(), key=lambda x: -x[1][1]):
            if bad > n / 10:
                yield bad / n, f'{name}: {bad} of {n} cases gave no comparison'


def check_stopped(hosts, open_beads):
    """Something stopped for a reason that has passed. The disk fills when nobody looks."""
    for name, h in hosts.items():
        if not h:
            yield 99, f'{name} did not answer'
            continue
        s = h['fuzz']
        if s and age(s['newest']) > 1:  # 26 Dec: PAUSE stands between the hourly runs, so alone it says nothing
            yield age(s['newest']), f'the fuzzer last ran {day(age(s["newest"]))} ago' + (f' ({" and ".join(s["stopped"])})' if s['stopped'] else '')
        if h['free_gb'] < 12:
            yield 50, f'{name} has {h["free_gb"]:.0f} GB free'
        if h.get('failed'):
            yield 40, f'{name}: scheduled jobs whose last run failed: {", ".join(h["failed"])} (journalctl -u, or --user -u)'
    # 20 Dec: AGENTS.md said keepers checked all of master every ten minutes; the last one had stopped on 24 November.
    # Now the nightly build (tools/xtask/src/nightly.rs) runs once a night on dna-koderbot and writes one line.
    last = max((h['nightly'] for h in hosts.values() if h and h.get('nightly') and h['nightly'][0][:2] == '20'), default=None)
    if any(hosts.values()) and (not last or age(last[0]) > 2):
        yield 70, 'no nightly build ' + (f'since {last[0]}' if last else 'has run yet') + ' (dna-koderbot:~/nightly-build/nights.tsv)'
    elif last and last[2] != 'green':
        yield 80, f'nightly build of {last[0]} at {last[1]}: {last[2]}, {last[4]} failed ({last[6]}); logs in dna-koderbot:~/nightly-build/logs/; one master-red bead, see AGENTS.md'
    # 25 Dec: a second run of one commit that leaves the publish to later (--commit --hold) made this line cry wolf
    elif last and last[8:9] and last[8][:2] != '20' and not any(h and age(h.get('published') or '2000-01-01') < 2 for h in hosts.values()):
        yield 80, f'nightly build of {last[0]} passed, but dnacalc.com was {last[8]}; log dna-koderbot:~/nightly-build/logs/{last[0]}.publish.log'
    # 28 Dec: the 22:00 run ended in a git error, so nothing was compared with Excel, and a red CalcVBA test stood beside it;
    # the later runs by hand were green, and only the last line was read
    for h in hosts.values():
        for step, found in ((h or {}).get('late') or {}).items():
            if found and re.match('failed|did not run', found[1]):
                yield 60, f'nightly build of {found[0]}, step {step}: {found[1]}'
        if h and 'compared' in h and (h['compared'] is None or h['compared'] > 0.6):
            yield 60, f'the nightly comparison with Excel {"has no finished result" if h["compared"] is None else "last ran " + day(h["compared"]) + " ago"}, so none from last night: see the lines of the 22:00 run in dna-koderbot:~/nightly-build/nights.tsv'
    # 30 Dec: the nightly run on Windows and the Mac never started, and no check read GitHub; the page to read is docs/maintenance/EVERY_SYSTEM.md
    # 1 Jan: two red runs were hidden behind a newer one that waited and two that were cancelled, so the newest with a result counts
    runs = [line.split('\t') for line in run('gh', 'api', 'repos/DnaCalc/DnaCalc/actions/workflows/every-system.yml/runs?per_page=20', '--jq', '.workflow_runs[] | [.created_at, .conclusion // "", .html_url] | @tsv').splitlines()]
    newest, ended = (runs or [None])[0], next((r for r in runs if r[1] not in ('', 'cancelled')), None)
    if not newest:
        yield 60, 'the tests on every system (GitHub, workflow every-system): gh gave no answer'
    elif age(newest[0]) > 0.6:
        yield 60, f'the tests on every system did not start last night: the newest run began {day(age(newest[0]))} ago ({newest[2]})'
    if ended and ended[1] != 'success':
        yield 60, f'the tests on every system: the newest run with a result ({day(age(ended[0]))} ago) ended in {ended[1]}: {ended[2]}'
    # 27 Dec: the Claude app updated itself at 05:49 and took the Excel answer service with it; no check looked
    excel = os.path.join(ROOT, '..', 'codex-runs', 'excel-service-v2')
    if os.path.exists(os.path.join(excel, 'status.json')) and age_of(os.path.join(excel, 'status.json')) > 1 / 24 and not os.path.exists(os.path.join(excel, 'stop')):
        yield 60, f'the Excel answer service on this PC has been down for {day(age_of(os.path.join(excel, "status.json")))}, and nobody asked it to stop'
    for pid_file in glob.glob(os.path.join(ROOT, '..', 'codex-runs', '*', 'loop.pid')):  # 10 Dec 2026: an app restart killed one
        lane = os.path.dirname(pid_file)
        with open(pid_file) as f:
            pid = re.sub(r'\D', '', f.read())
        if age_of(pid_file) > 14 or any(os.path.exists(os.path.join(lane, x)) for x in ('STOP', 'PAUSED')):
            continue
        with open(os.path.join(lane, 'loop.log'), errors='replace') as f:
            ended = re.search(r'(loop done|end exit 0)$', f.read().rstrip())  # 16 Dec: one-shot lanes such as wck1 end so
        if not ended and f' {pid} ' not in (run('tasklist', '/NH', '/FI', f'PID eq {pid}') or ''):
            # 22 Dec: vbe2 died on 10 Dec asking the owner for four minutes at the keyboard; that ask was listed two days, then never again
            report = os.path.join(lane, 'report.md')
            filed = any('owner-question' in (b.get('labels') or []) and os.path.basename(lane) in b['title'] for b in open_beads)
            asks = not filed and os.path.exists(report) and re.search(r'^#+ *For the owner', open(report, encoding='utf-8', errors='replace').read(), re.M | re.I)
            yield 60, f'the Windows lane {os.path.basename(lane)} died without finishing' + ('; its report asks the owner for something: put each ask in an owner-question bead' if asks else '')


def check_stale(hosts, open_beads):
    """A published number older than what it describes. The fuzzer's table here, which
    dnacalc.com/status shows, was 16 days old on 10 December 2026 with 19 of 532 functions in it."""
    path = os.path.join(ROOT, 'crates', 'calc-func', 'fuzz-status.tsv')
    with open(path, encoding='utf-8') as f:
        rows = list(csv.DictReader(f, delimiter='\t'))
    newest = max((r['last'] for r in rows), default='')
    if newest and age(newest) > 4:
        yield age(newest), f'fuzzer table: {day(age(newest))} old, {len(rows)} functions (on dna-firehorse: cargo xtask fuzz smart keep, then commit both repositories)'
    try:
        page = urllib.request.urlopen(urllib.request.Request('https://dnacalc.com/status/', headers={'User-Agent': 'housekeeping'}), timeout=20).read().decode('utf-8', 'replace')
        shown = re.search(r'(\d+) functions · [\d,]+ in the last bits · [\d,]+ open differences · last visit ([\d-]+)', page)
        asked = sum(r['asked'] != '0' for r in rows)
        if shown and (int(shown[1]), shown[2]) != (asked, newest):
            yield age(shown[2]), f'dnacalc.com/status shows {shown[1]} fuzzed functions of {shown[2]}; the table here has {asked} of {newest}: publish the site'
    except Exception as e:
        yield 99, f'dnacalc.com/status: {e}'
    # 23 Dec: dnacalc.com/status had shown the corpus count of 22 November for a month, and no check read its date
    with open(os.path.join(ROOT, 'docs', 'plan', 'RELEASES.md'), encoding='utf-8') as f:
        commit = re.search(r'formula cells \(commit (\w+)\)', f.read())
    last = commit and run('git', '-C', ROOT, 'log', '-1', '--format=%cI', commit[1]).strip()
    if last and age(last) > 5:
        yield age(last), f'workbook corpus count on dnacalc.com/status: {day(age(last))} old (the last step of the nightly build renews it)'
    for path, limit, how in (('crates/calc-func/witness-status.tsv', 3, 'the last step of the nightly build renews it: see ~/nightly-build/logs/<date>.differences.log'),
                             ('docs/fun/function-bank-data.js', 8, 'docs/fun/tools/refresh_function_bank.py')):
        last = run('git', '-C', ROOT, 'log', '-1', '--format=%cI', '--', path).strip()
        if last and age(last) > limit:
            yield age(last), f'{os.path.basename(path)}: {day(age(last))} old ({how})'


def check_fuzz_bugs(hosts, open_beads):
    """Differences the function fuzzer found that nobody made a test of. The test files themselves say which
    are kept: on 26 December 2026 eight were listed that had been tests for a day, since the fuzzer's own
    list of them (published.jsonl) was never written."""
    kept = set()
    for path in glob.glob(os.path.join(ROOT, 'tools', 'xtask-harness', 'cell-context', 'functions-fuzz-*.json')):
        with open(path, encoding='utf-8') as f:
            tests = json.load(f)
        kept |= {(c['formula'], json.dumps(tests['layouts'][c['layout']]['sheets'][0]['cells'], sort_keys=True)) for c in tests['cases']}
    for h in hosts.values():
        for function, found, case, formula, cells in (h and h['fuzz'] or {}).get('left', []):
            if age(found) > 2 and (formula, json.dumps(cells, sort_keys=True)) not in kept:
                yield age(found), f'{function}: a difference from Excel found {day(age(found))} ago is no test yet: {case} (on dna-firehorse: cargo xtask fuzz smart keep)'


def check_tracker(hosts, open_beads):
    """Work nobody is holding: started and left, freed when its blocker closed, urgent and
    untouched, or an epic with nothing under it."""
    index = {b['id']: b for b in beads()}
    done = lambda i: index.get(i, {}).get('status') in ('closed', 'tombstone')
    children = collections.defaultdict(list)
    for b in index.values():
        for d in b.get('dependencies') or []:
            if d['type'] == 'parent-child':
                children[d['depends_on_id']].append(b['id'])
    # 26 Dec: six beads whose work had been on master for two weeks still stood as started; the commit says where to look
    landed = {}
    for line in run('git', '-C', ROOT, 'log', '--since=90 days ago', '--format=%h %s').splitlines():
        if not re.search(r'tracker|claim|record|track ', line, re.I):
            for bead in re.findall(r'dc-[a-z0-9]+(?:[-.][a-z0-9]+)*', line):
                landed.setdefault(bead, line.split()[0])
    for b in open_beads:
        quiet, text = age(b['updated_at']), f'{b["id"]} {b["title"][:80]}'
        blockers = [d['depends_on_id'] for d in b.get('dependencies') or [] if d['type'] == 'blocks']
        if b['issue_type'] == 'epic':
            if quiet > 7 and all(done(x) for x in children[b['id']]):
                yield quiet, f'{text}: an epic with no open work under it'
        elif b['status'] == 'in_progress' and quiet > 4:
            yield quiet, f'{text}: started, untouched for {day(quiet)}' + (f'; last commit {landed[b["id"]]}' if b['id'] in landed else '')
        elif blockers and all(map(done, blockers)) and quiet > 4:
            yield quiet, f'{text}: what it waited for is done, untouched for {day(quiet)}'
        elif b['priority'] <= 1 and quiet > 14:
            yield quiet, f'{text}: urgent, untouched for {day(quiet)}'


WAITING = re.compile(r'unreachable|once .{0,30} is (back|reachable)|needs? ssh|blocked on (the )?(host|machine|network|quota)', re.I)


def check_waiting(hosts, open_beads):
    """Parked for an obstacle that is long gone: dc-j9k.230 waited 15 days for a host that was back
    the next morning, and held the answer to 133 false alarms."""
    for b in open_beads:
        last = (b.get('comments') or [{}])[-1].get('text') or b.get('description') or ''
        if age(b['updated_at']) > 3 and WAITING.search(b['title'] + ' ' + last):
            yield age(b['updated_at']), f'{b["id"]} {b["title"][:80]}: parked {day(age(b["updated_at"]))}'


def check_differences(hosts, open_beads):
    """Differences from Excel that nobody has explained, and explanations that no longer hold: docs/maintenance/RESULTS.md.
    `cargo xtask differences status` says the same with the cases."""
    with open(os.path.join(ROOT, 'crates', 'calc-func', 'difference-causes.json'), encoding='utf-8') as f:
        causes = {c['id']: c for c in json.load(f)['causes']}
    with open(os.path.join(ROOT, 'crates', 'calc-func', 'differences.tsv'), encoding='utf-8') as f:
        rows = list(csv.DictReader(f, delimiter='\t', quoting=csv.QUOTE_NONE))
    cases, held = collections.Counter(r['cause'] for r in rows), {b['id'] for b in open_beads}
    # 2 Jan: the fuzzer records a known question again in a new set; five of those had three causes listed as grown.
    asked = collections.Counter(c for c, *_ in {(r['cause'], r['formula'], r['excel'], r['ours']) for r in rows})
    new = collections.Counter(r['function'] for r in rows if r['cause'] not in causes)
    if new:
        yield 100 + sum(new.values()), f'{sum(new.values())} new differences from Excel, most in {new.most_common(1)[0][0]}: give each a cause'
    for id, cause in causes.items():
        if not cases[id]:
            yield 1, f'{id}: nothing shows this difference any more: take it out of difference-causes.json'
        elif asked[id] > cause['cases']:
            yield 50, f'{id}: {asked[id]} different questions, and it was decided on {cause["cases"]}: look at the others'
        elif cause['decision'] in ('repair', 'ask') and cause['bead'] not in held:
            yield cases[id], f'{id}: {cases[id]} cases still differ from Excel and {cause["bead"]} is not open'


def check_owner(hosts, open_beads):
    """What the owner asked for and what waits for the owner's answer (labels owner-asked and
    owner-question). These lived only in the coordinator's head. And what a lane wants the owner
    to know: on 10 December 2026 one sat in a report for two hours."""
    for path in glob.glob(os.path.join(ROOT, '..', 'codex-runs', '*', 'report.md')):
        if age_of(path) < 2:
            with open(path, encoding='utf-8', errors='replace') as f:
                if re.search(FOR_OWNER, f.read(), re.M | re.I):
                    yield 60, f'the report of lane {os.path.basename(os.path.dirname(path))} has a message for the owner: pass it on'
    for host, h in hosts.items():
        for lane in (h or {}).get('owner', []):
            yield 60, f'{host}: the report of lane {lane} has a message for the owner: pass it on'
    for b in open_beads:
        labels = b.get('labels') or []
        # 29 Dec: whether Unguarded may copy raw memory waited 11 days for the owner in the last comment of a bead with neither label
        last = ((b.get('comments') or [{}])[-1].get('text') or '')
        if not {'owner-asked', 'owner-question'} & set(labels) and re.search(r"waiting (for|on) the owner|wait on the owner|the owner's (decision|answers?)\b|owner's decision", last, re.I):
            yield age(b['comments'][-1]['created_at']), f'{b["id"]} {b["title"][:60]}: its last comment waits for the owner, and nobody was asked: decide it, or put it in an owner-question bead'
        if 'owner-asked' in labels or 'owner-question' in labels:
            kind = 'asked' if 'owner-asked' in labels else 'waiting for an answer'
            yield age(b['created_at']), f'{b["id"]} {b["title"][:90]} ({kind} {day(age(b["created_at"]))} ago)'


def check_lanes(hosts, open_beads):
    """A handover nobody picked up: instructions to a lane that had stopped, questions for Windows,
    a note for another lane."""
    for host, h in hosts.items():
        for lane, days, notes in (h or {}).get('lanes', []):
            yield days, f'{host} {lane}: {"; ".join(notes)} ({day(days)} ago)'
        if h and h['unread']:  # to clear one: read the answers and say so in the lane's report.md
            yield 95, f'{host}: Windows answers came after these lanes had stopped, so perhaps nobody read them: {", ".join(sorted(h["unread"]))}'
        if h and h['windows']:
            yield 90, f'{host}: {h["windows"]} lanes of the last week left steps for Windows with no answer beside them'


def check_public(hosts, open_beads):
    """What people can get has fallen behind what we have."""
    for path, limit in PAGES.items():
        try:
            request = urllib.request.Request('https://dnacalc.com' + path, method='HEAD', headers={'User-Agent': 'housekeeping'})
            with urllib.request.urlopen(request, timeout=20) as reply:
                stamp = reply.headers.get('Last-Modified')
            old = stamp and (time.time() - time.mktime(time.strptime(stamp, '%a, %d %b %Y %H:%M:%S %Z')) + time.timezone) / 86400
            if old and old > limit:
                yield old, f'dnacalc.com{path} was last published {day(old)} ago'
        except Exception as e:
            yield 99, f'dnacalc.com{path}: {e}'
    try:
        with ssl.create_default_context().wrap_socket(socket.create_connection(('dnacalc.com', 443), 15), server_hostname='dnacalc.com') as c:
            left = (ssl.cert_time_to_seconds(c.getpeercert()['notAfter']) - time.time()) / 86400
        if left < 14:
            yield 60, f'dnacalc.com: the certificate runs out in {day(left)}'
    except OSError as e:
        yield 99, f'dnacalc.com: {e}'
    # Owner 21 Dec 2026: the Handbook runs on the newest commit whose nightly build passed.
    # (13 Dec: the live Handbook ran the engine of 9 November; 16-21 Dec the fuzzer kept the engine of 16 Dec.)
    good = next((h['green'][1] for h in hosts.values() if h and h.get('green')), None) or GOOD_BEFORE_FIRST_GREEN
    when = lambda c: int(run('git', '-C', ROOT, 'log', '-1', '--format=%ct', c).strip() or 0)
    try:
        get = lambda url: json.load(urllib.request.urlopen(urllib.request.Request(url, headers={'User-Agent': 'housekeeping'}), timeout=20))
        rev = get('https://handbook.dnacalc.com/api/build.json')['source_revision']
        pin = get(f'https://raw.githubusercontent.com/DnaCalc/ExcelFunctionsHandbook/{rev}/tools/efh-engine/source.json')['revision']
        if not pin.startswith(good) and when(pin) < when(good):
            yield (time.time() - when(pin)) / 86400, f'handbook.dnacalc.com computes with {pin[:9]}, not {good[:9]} (the newest nightly build that passed): pin it in ExcelFunctionsHandbook tools/efh-engine/source.json (revision and `git archive {good[:9]} | sha256sum` on dna-koderbot) and make the Cargo.lock beside it from that commit\'s own, push, run ~/codex-runs/handbook-daily/handbook-daily.sh there'
        # 27 Dec: its pages called 46 functions different from Excel, by figures of three days before
        figures = get(f'https://raw.githubusercontent.com/DnaCalc/ExcelFunctionsHandbook/{rev}/data/calcfunc/pin.json')['commit']
        if when(figures) and time.time() - when(figures) > 4 * 86400:
            yield (time.time() - when(figures)) / 86400, f'handbook.dnacalc.com compares with Excel by the figures of {figures[:9]}: see why tools/efh-calcfunc/refresh.sh on dna-koderbot did not take the last night\'s (~/nightly-build/measured/refresh.log)'
    except Exception as e:
        yield 99, f'handbook.dnacalc.com engine: {e}'
    built = [os.path.getmtime(f) for f in glob.glob(os.path.join(ROOT, '..', 'codex-runs', '*', 'installer', '**', '*.msi'), recursive=True)]
    old = (time.time() - max(built)) / 86400 if built else None
    if old is None or old > 14:
        yield old or 30, 'no Windows installer built ' + (f'for {day(old)}' if old else 'that I can find')


def check_docs(hosts, open_beads):
    """A page that points at a file that is gone, or says that a bead which is not in the tracker owns
    the work: on 17 December 2026 the clean-up of CalcFunc-Evidence had waited 25 days under such a name."""
    broken, known, lost = collections.Counter(), {b['id'] for b in beads()}, {}
    for path in run('git', '-C', ROOT, 'ls-files', '*.md').split():
        if path.startswith(('migration/', 'docs/architecture/review-')):  # 20 Dec: reviews keep prompts written for other repositories
            continue
        with open(os.path.join(ROOT, path), encoding='utf-8', errors='replace') as f:
            text = re.sub(r'```.*?```', '', f.read(), flags=re.S)
        for bead in re.findall(r'`?(dc-[a-z0-9]+(?:[-.][a-z0-9]+)*)`? owns', text):
            if bead not in known:
                lost[bead] = path
        for link in re.findall(r'\]\(([^)#:\s]+)(?:#[^)\s]*)?\)', text):
            if not link.startswith(('/', '{{')) and re.search(r'\.\w+$', link) and not os.path.exists(os.path.join(ROOT, os.path.dirname(path), link)):
                broken[path] += 1
    if broken:
        yield sum(broken.values()), f'{sum(broken.values())} links to files that are gone, most in {broken.most_common(1)[0][0]}'
    for bead, path in lost.items():
        yield 50, f'{path} says {bead} owns some work, and no such bead exists'
    # 19 Dec: "17 switched off" were 11 comments, 4 research scratch files and 2 tests that say why just above
    hits = run('git', '-C', ROOT, 'grep', '-B4', '-E', r'^\s*#\[ignore\]\s*$', '--', '*.rs', ':!docs').split('\n--\n')
    off = sum(bool(h.strip()) and '///' not in h for h in hits)
    if off:
        yield off, f'{off} tests switched off without saying why'


def check_loose(hosts, open_beads):
    """Finished work left uncommitted, unpushed or stashed in a clone nobody has used for a day."""
    for host, h in hosts.items():
        for name, dirty, ahead, stash, head in (h or {}).get('clones', []):
            # 19 Dec: "209 unpushed commits" were all on master, merged through another clone; the clone had not fetched
            if ahead and subprocess.run(['git', '-C', ROOT, 'merge-base', '--is-ancestor', head, 'origin/master'], capture_output=True).returncode == 0:
                ahead = 0
            if not (dirty or ahead or stash):
                continue
            parts = [f'{n} {w}' for n, w in ((dirty, 'changed files'), (ahead, 'unpushed commits'), (stash, 'stashes')) if n]
            yield dirty + 10 * ahead + stash, f'{host} {name}: {", ".join(parts)}'
    junk = [x[3:] for x in run('git', '-C', ROOT, 'status', '--porcelain').splitlines() if x.startswith('??')]
    if junk:
        yield 1, f'here: {len(junk)} stray files ({junk[0][:40]})'


CHECKS = [('For the owner', check_owner), ('Stopped', check_stopped), ('Tests that are not testing', check_tests),
          ('Handovers', check_lanes), ('What people see', check_public), ('Out-of-date numbers', check_stale),
          ('Differences from Excel', check_differences), ('Work nobody holds', check_tracker), ('Parked', check_waiting), ('Fuzzer bugs', check_fuzz_bugs),
          ('Docs and tests', check_docs), ('Loose work', check_loose)]


def main():
    sys.stdout.reconfigure(encoding='utf-8')
    show_all = '--all' in sys.argv
    hosts = {h: probe(h, fuzz) for h, fuzz in HOSTS.items()}
    open_beads = [b for b in beads() if b['status'] not in ('closed', 'tombstone', 'deferred')]
    counts, page = {}, []
    for title, check in CHECKS:
        items = sorted(check(hosts, open_beads), key=lambda x: -x[0])
        counts[title] = len(items)
        if items:
            page.append(f'{title}: {len(items)}')
            page += [f'  {text}' for _, text in (items if show_all else items[:3])]
    old = {}
    if os.path.exists(HISTORY):
        with open(HISTORY, encoding='utf-8') as f:
            rows = [r for r in csv.DictReader(f, delimiter='\t') if r['date'] < f'{datetime.date.today()}']
        old = rows[-1] if rows else {}
    was = f' ({old["total"]} on {old["date"]})' if old else ''
    print(f'{datetime.datetime.now():%H:%M} housekeeping: {sum(counts.values())} things{was}')
    print('\n'.join(page))
    weekday = datetime.date.today().weekday()
    print('Today, with fresh eyes:', WALKS[weekday])
    pick = random.Random(datetime.date.today().isoformat())
    old_beads = [b for b in open_beads if age(b['updated_at']) > 7]
    for b in pick.sample(old_beads, min(len(old_beads), 20 if weekday == 5 else 5)):
        print(f'  still true? {b["id"]} {b["title"][:90]}')
    new = not os.path.exists(HISTORY)
    with open(HISTORY, 'a', encoding='utf-8', newline='') as f:
        w = csv.writer(f, delimiter='\t', lineterminator='\n')
        if new:
            w.writerow(['date', 'total', *counts])
        w.writerow([datetime.date.today(), sum(counts.values()), *counts.values()])


if __name__ == '__main__':
    main()
