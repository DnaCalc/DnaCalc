from pathlib import Path
from dnacalc import Engine
from zipfile import ZipFile
from xml.etree import ElementTree as ET

for name, amount in [('North/Sales.xlsx',150),('South/Sales.xlsx',250),('South/Other.xlsx',250)]:
    Path(name).parent.mkdir(exist_ok=True)
    with Engine() as e:
        b=e.new_workbook()
        b['A1:B1']=[['Sales',amount]]
        b.save(name)

for kind in ['same','different']:
    paths=[Path('North/Sales.xlsx').absolute(),Path('South/Sales.xlsx' if kind=='same' else 'South/Other.xlsx').absolute()]
    for opened in ['NS','SN']:
        for entered in ['NS','SN']:
            output=f'py-{kind}-{opened}-{entered}.xlsx'
            with Engine() as e:
                books=[e.open_workbook(paths['NS'.index(k)]) for k in opened]
                summary=e.new_workbook()
                summary['A1:A3']=['North','South','Total']
                for k in entered:
                    i='NS'.index(k)
                    path=paths[i]
                    summary[f'B{i+1}']=f"='{path.parent}/[{path.name}]Sheet1'!$B$1"
                summary['B3']='=SUM(B1:B2)'
                summary.calculate(True)
                print(output,summary['B1:B3'],end=' ')
                summary.save(output)
            with ZipFile(output) as z:
                print([Path(ET.fromstring(z.read(n))[0].get('Target')).parent.name
                       for n in z.namelist() if n.startswith('xl/externalLinks/_rels/')])
