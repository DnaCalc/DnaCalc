"""Prepare local sales reports. Only the relative filename of South's copy changes."""
from pathlib import Path
from zipfile import ZipFile
from dnacalc import Engine

for name, amount in [('North/Sales.xlsx',150), ('South/Other.xlsx',250)]:
    Path(name).parent.mkdir(exist_ok=True)
    with Engine() as engine:
        book = engine.new_workbook()
        book['A1:B1'] = [['Sales',amount]]
        book.save(name)
Path('South/Sales.xlsx').write_bytes(Path('South/Other.xlsx').read_bytes())

for name, order in [('normal','NS'),('reverse','SN')]:
    with Engine() as engine:
        north = engine.open_workbook('North/Sales.xlsx')
        south = engine.open_workbook('South/Other.xlsx')
        summary = engine.new_workbook()
        summary['A1:A3'] = ['North','South','Total']
        for branch in order:
            if branch == 'N':
                summary['B1'] = "='North/[Sales.xlsx]Sheet1'!$B$1"
            else:
                summary['B2'] = "='South/[Other.xlsx]Sheet1'!$B$1"
        summary['B3'] = '=SUM(B1:B2)'
        assert summary['B3'] == 400
        summary.save(name+'-distinct.xlsx')
    with ZipFile(name+'-distinct.xlsx') as src, ZipFile(name+'.xlsx','w') as dst:
        for info in src.infolist():
            data = src.read(info)
            if info.filename.startswith('xl/externalLinks/_rels/'):
                data = data.replace(b'South/Other.xlsx',b'South/Sales.xlsx')
            dst.writestr(info,data)
