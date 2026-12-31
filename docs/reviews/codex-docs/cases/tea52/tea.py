from dnacalc import Engine
with Engine() as engine:
    prices = engine.new_workbook()
    prices['A1:B4'] = [['Item','Price'],['Milk',150],['Bread',200],['Tea',65]]
    prices.save('Sales.xlsx')

for mode in ['first','save','full','range','sum']:
    with Engine() as engine:
        prices = engine.open_workbook('Sales.xlsx')
        order = engine.new_workbook()
        order['A1:B4'] = [['Product','Milk'],['Units',3],['Price',None],['Due',None]]
        order['B3'] = """=XLOOKUP(B1,'[Sales.xlsx]Sheet1'!A2:A4,'[Sales.xlsx]Sheet1'!B2:B4,"Hold")"""
        order['B4'] = '=IF(ISNUMBER(B3),B2*B3,"Hold")'
        if mode == 'sum':
            order['A5'] = 'Check'
            order['B5'] = "=SUM('[Sales.xlsx]Sheet1'!B2:B4)"
        assert order['B4'] == 450
        if mode != 'first':
            order.save('py-milk-'+mode+'.xlsx')
        order['B1'] = 'Tea'
        if mode == 'full':
            order.calculate(True)
        if mode == 'range':
            print('Range',order.application.get('Range','B4').Value2)
        print(mode,prices['B4'],order['B3'],order['B4'])
        order.save('py-tea-'+mode+'.xlsx')
