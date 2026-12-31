import json, shutil, subprocess, pexpect
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET

def cli(*args):
    return json.loads(subprocess.check_output(['dnacalc', *args, '--json']))

right, down, extend = '\x1b[C', '\x1b[B', '\x1b[1;2B'
for source, dest, steps, formula in [
        ('north','proposed',3,'\x1b='),
        ('south','other',2,'\x1b='),
        ('all','all-sales',4,'\x1b='),
        ('north','visible',3,'=SUBTOTAL(9,B2:B4)')]:
    path = dest+'.xlsx'
    shutil.copyfile(source+'.xlsx', path)
    with pexpect.spawn('dnacalc',['tui',path],dimensions=(24,110),timeout=8,encoding='utf8') as p:
        p.expect('F1 keys|keys')
        for key in [right]+[down]*steps+[formula,'\r','\x13']:
            p.send(key)
        p.expect('Saved')
        if formula=='\x1b=':
            assert '=SUM(B2:B4)' in p.before
        p.send('\x11')
        p.expect(pexpect.EOF)
    assert p.exitstatus==0
    result=cli('get',path,'B5')['cells'][0]
    print(dest,result['formula'],result['cached'],result['value'],cli('diff',path)['matched'])
    print(cli('print',path,'--out',dest+'.png')['files'])
    with ZipFile(path) as z:
        sheet=ET.fromstring(z.read('xl/worksheets/sheet1.xml'))
        print('hidden', [r.get('r') for r in sheet.findall('.//{*}row') if r.get('hidden')=='1'])
