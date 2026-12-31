import json,shutil,subprocess,io,pexpect
from pathlib import Path
def cli(op,name,*args):
    r = subprocess.run(['dnacalc',op,name+'.xlsx',*args,'--json'],capture_output=True,check=True)
    Path(name+'-'+op+'.json').write_bytes(r.stdout)
    return json.loads(r.stdout)
def check(name):
    rows = cli('get',name,'B1','B2','B3')['cells']
    assert cli('diff',name)['matched'] == 3
    assert cli('print',name,'--out',name+'.pdf')['pages']==1
    print(name,[(c['formula'],c['cached']['value'],c['value']['value']) for c in rows],flush=True)
for original in ['normal','reverse','normal-distinct','reverse-distinct']:
    check(original)
    for mode in ['enter','escape','undo','other']:
        name=original+'-'+mode
        path=name+'.xlsx'
        shutil.copyfile(original+'.xlsx',path)
        with pexpect.spawn('dnacalc',['tui',path],dimensions=(26,126),encoding='utf8',timeout=15) as p:
            log=io.StringIO()
            p.logfile_read=log
            p.expect_exact('F1 keys')
            second=original.startswith('normal') != (mode=='other')
            p.send('\x1b[C'+('\x1b[B' if second else ''))
            p.send('\x1bOQ')
            p.expect_exact('Edit')
            p.send('\x1b' if mode=='escape' else '\r')
            p.expect_exact('Ready')
            if mode=='undo':p.send('\x1a')
            p.send('\x13')
            p.expect_exact('Saved')
            p.send('\x11')
            p.expect(pexpect.EOF)
        assert p.exitstatus==0
        Path(name+'.raw').write_text(log.getvalue())
        check(name)
    if original=='normal':
        for mode,f in [('number','=[2]Sheet1!$B$1'),('full',"='"+str(Path('South').absolute())+"/[Sales.xlsx]Sheet1'!$B$1")]:
            cli('set',original,'B2',f,'--out',mode+'.xlsx')
            check(mode)
