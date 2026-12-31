"""Use private terminals for both copies. No system clipboard needed."""
import base64
import json
import pexpect
import shutil
import subprocess

def start(file):
    p=pexpect.spawn('dnacalc',['tui',file,'--locale',loc],
                    dimensions=(24,120),encoding='utf8',timeout=10)
    p.expect_exact('F1 keys')
    return p

right, down = '\x1b[C','\x1b[B'
for loc in ['sv-SE','de-DE','nb-NO','pl-PL','da-DK','cs-CZ','ru-RU','hu-HU']:
    with start('bill.xlsx') as src:
        src.send(right+down*3)
        src.send('\x03')
        src.expect(r'\x1b\]52;c;([A-Za-z0-9+/=]+)')
        payment=base64.b64decode(src.match[1]).decode()
        src.send('\x11')
        src.expect(pexpect.EOF)
    assert src.exitstatus==0
    file=loc+'-terminal.xlsx'
    shutil.copyfile('bill.xlsx',file)
    with start(file) as dst:
        dst.send(right+down)
        dst.send('\x1b[200~'+payment+'\x1b[201~')
        dst.send('\x13')
        dst.expect_exact('Saved')
        dst.send('\x11')
        dst.expect(pexpect.EOF)
    assert dst.exitstatus==0
    cells=json.loads(subprocess.check_output(['dnacalc','get',file,'B2','B3','B4','B5',
                     '--locale',loc,'--json']))['cells']
    print(loc,repr(payment),[c['value']['value'] for c in cells],flush=True)
    subprocess.run(['dnacalc','diff',file,'--locale',loc],check=True,stdout=subprocess.DEVNULL)
