import json, pexpect, shutil, subprocess, time

for source, dest in [('planner','changed'),('shared','control')]:
    filename = dest+'.xlsx'
    shutil.copyfile(source+'.xlsx', filename)
    subprocess.run(['dnacalc','skin','validate',source+'.json','--workbook',filename], check=True)
    terminal = pexpect.spawn('dnacalc',['tui',filename,'--app'],dimensions=(24,110),encoding='utf8',timeout=10)
    try:
        terminal.expect('F1 keys')
        for key in ['\t','\r','\t','400000','\t','\x1b[H','\r',
                    '\t','\t','\t','300000','\t','\x1b[F','\x1b[Z','\r']:
            terminal.send(key)
            time.sleep(.12)
        terminal.send('\x13')
        terminal.expect('Saved')
        terminal.send('\x11')
        terminal.expect(pexpect.EOF)
    finally:
        terminal.close()
    assert terminal.exitstatus == 0
    subprocess.run(['dnacalc','get',filename,'B1','B4'],check=True)
    subprocess.run(['dnacalc','diff',filename],check=True)
