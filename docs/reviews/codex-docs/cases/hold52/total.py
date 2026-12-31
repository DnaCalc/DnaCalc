from dnacalc import Engine
from pathlib import Path
import os

cases = {
    'close': '=INDEX(STOCKHISTORY("MSFT",46000,46000,0,0,1),1,1)',
    'guide': '=STOCKHISTORY("MSFT", 46000)',
    'error': '=NA()',
    'blank': None,
    'zero': 0,
    'known': 150,
}

for name, value in cases.items():
    Path(name).mkdir(exist_ok=True)
    os.chdir(name)
    with Engine() as engine:
        prices = engine.new_workbook()
        prices['A1:B3'] = [['Cash',75],['Share',None],['Credit',65]]
        prices['B2'] = value
        prices['A4'] = 'Total'
        prices['B4'] = '=SUM(B1:B3)'
        prices.save('Prices.xlsx')
    with Engine() as engine:
        prices = engine.open_workbook('Prices.xlsx')
        prices.calculate(True)
        statement = engine.new_workbook()
        statement['A1:A6'] = ['Cash','Share','Credit','Total','Direct','Count']
        for row in range(1,4):
            statement[f'B{row}'] = f"='[Prices.xlsx]Sheet1'!B{row}"
        statement['B4'] = '=IF(COUNT(B1:B3)=3,SUM(B1:B3),"Hold")'
        statement['B5'] = "=SUM('[Prices.xlsx]Sheet1'!B1:B3)"
        statement['B6'] = '=COUNT(B1:B3)'
        statement.calculate(True)
        print(name, prices['B2'], prices['B4'], prices.why('B2') is not None,
              statement['B2'], statement['B4:B6'], statement.why('B2'))
        statement.save('py.xlsx')
    os.chdir('..')
