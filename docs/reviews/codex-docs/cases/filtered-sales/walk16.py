import json, shutil, subprocess, pexpect
from zipfile import ZipFile
from xml.etree import ElementTree as ET

right, down, extend = '\x1b[C', '\x1b[B', '\x1b[1;2B'
for dest, select, advance in [
        ('enter',[extend],'\r'), ('tab',[extend],'\t'),
        ('single',[],'\r'), ('visible-only',[extend,'\x1b;'],'\r'),
        ('arrow',[extend],down)]:
    path = dest+'.xlsx'
    shutil.copyfile('visible.xlsx', path)
    with pexpect.spawn('dnacalc',['tui',path],dimensions=(24,110),timeout=8,encoding='utf8') as p:
        p.expect('keys')
        for key in [right,down]+select+['160',advance,'90','\r','\x13']:
            p.send(key)
        p.expect('Saved')
        p.send('\x11')
        p.expect(pexpect.EOF)
    assert p.exitstatus==0
    args=['dnacalc','get',path,'B2','B3','B4','B5','--json']
    cells=json.loads(subprocess.check_output(args))['cells']
    print(dest, [c['value']['value'] for c in cells],
          json.loads(subprocess.check_output(['dnacalc','diff',path,'--json']))['matched'])
    with ZipFile(path) as z:
        xml=ET.fromstring(z.read('xl/worksheets/sheet1.xml'))
        assert xml.find('.//{*}row[@r="3"]').get('hidden')=='1'
