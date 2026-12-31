from pathlib import Path
from dnacalc import Engine,UNGUARDED
for name in ['Current/Order.xlsx','Current/Saved.xlsx','Archive/Saved.xlsx','Current/Four.xlsx','Archive/Four.xlsx']:
    for folder in ['Current','Archive']:
        with Engine(macros=UNGUARDED) as e:
            prices=e.open_workbook(Path(folder+'/Prices.xlsx').absolute())
            order=e.open_workbook(Path(name).absolute())
            first=order['B3']
            total=order.application.get('Range','B3').Value2
            order.calculate(True)
            print(name,folder,first,total,order['B3'])
            order.save(name[:-5]+'-'+folder+'.xlsx')
