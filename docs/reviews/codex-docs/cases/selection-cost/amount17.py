"""Check only the terminal output of three local copies. Requires pexpect and dnacalc."""
from pathlib import Path
import shutil
import subprocess
import time
import re
import pexpect

right, down, extend, f9 = "\x1b[C", "\x1b[B", "\x1b[1;2B", "\x1b[20~"
for filename, edit in [('stale', False), ('manual', True), ('fixed', False)]:
    source = filename + '.xlsx'
    dest = 'view-' + source
    if Path(dest).exists():
        raise SystemExit('Start with the three original files in a new directory.')
    shutil.copyfile(source, dest)
    result = subprocess.run(['dnacalc','diff',source,'--cells'],capture_output=True,text=True)
    print(filename, 'diff exit', result.returncode)
    p = pexpect.spawn('dnacalc',['tui', dest],dimensions=(22,132),encoding='utf8',timeout=12)
    screen = [[' '] * 132 for _ in range(22)]

    def draw(data):
        row, col = 0, 0
        for part in re.split(r'(\x1b(?:\[[0-9;?<>:=]*[a-zA-Z]|\]0;[^\x07]*\x07|\(B))', data):
            if part.startswith('\x1b'):
                if part.endswith('H'):
                    row, col = [int(n)-1 for n in part[2:-1].split(';')]
            else:
                for char in part:
                    if col < 132 and row < 22:
                        screen[row][col] = char
                    col += 1

    def send(keys):
        if keys:
            p.send(keys)
        data = ''
        end = time.monotonic() + 0.21
        try:
            while time.monotonic() < end:
                data += p.read_nonblocking(65536, timeout=0.09)
        except (pexpect.TIMEOUT, pexpect.EOF):
            pass
        draw(data)

    try:
        p.expect('Calculate|keys')
        draw(p.before + p.after)
        send('')
        send(right + down * (2 if edit else 3))
        if edit:
            send('125\r')
        send(extend)
        for step in ['before F9', 'after F9']:
            if step == 'after F9':
                send(f9)
            print(step)
            for index in (0, 4, 5, 6, 21):
                print(' '.join(''.join(screen[index]).split()))
        if edit:
            send("\x13")
        p.send('\x11')
        p.expect(pexpect.EOF)
    finally:
        p.close()
    assert p.exitstatus == 0
