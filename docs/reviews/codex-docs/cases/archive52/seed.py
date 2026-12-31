from pathlib import Path
from dnacalc import Engine
import os
for folder,price in [('Current',150),('Archive',75)]:
    Path(folder).mkdir(exist_ok=True)
    with Engine() as e:
        prices=e.new_workbook()
        prices['A1:B1']=[['Rate',price]]
        prices.save(folder+'/Prices.xlsx')
os.chdir('Current')
with Engine() as e:
    prices=e.open_workbook('Prices.xlsx')
    order=e.new_workbook()
    order['A1:A3']=['Rate','Units','Total']
    order['B1']="='[Prices.xlsx]Sheet1'!B1"
    order['B2']=3
    order['B3']='=B1*B2'
    assert order['B3']==450
    order.save('Order.xlsx')
