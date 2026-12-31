import pexpect
import subprocess

for name in ['byname','byaddress']:
    subprocess.run(['dnacalc','skin','validate',name+'.json','--workbook',name+'.xlsx'],check=True)
    subprocess.run(['dnacalc','diff',name+'.xlsx'],check=True)
    p=pexpect.spawn('dnacalc',['tui',name+'.xlsx','--app'],dimensions=(30,120),encoding='utf8',timeout=12)
    try:
        p.expect('F1 keys')
        print(name,[word for word in ['200000','1073.643246','Schedule','Source missing','Interest','Balance'] if word in p.before])
        p.send('\x11')
        p.expect(pexpect.EOF)
    finally:
        p.close()
    print('Exit',p.exitstatus)
