from dnacalc import Engine
for mode in ['read', 'full', 'label', 'range', 'rewrite']:
    with Engine() as engine:
        book = engine.new_workbook()
        book['A1:B1'] = [['Price', 150]]
        book.save('Prices.xlsx')
    with Engine() as engine:
        prices = engine.open_workbook('Prices.xlsx')
        order = engine.new_workbook()
        order['A1:A3'] = ['Price','Units','Due']
        link = "='[Prices.xlsx]Sheet1'!$B$1"
        order['B1'] = link
        order['B2'] = 3
        order['B3'] = '=B1*B2'
        first = order['B3']
        prices['B1'] = 250
        prices.calculate(True)
        prices.save('Prices.xlsx')
        if mode == 'label':
            assert order.application.get('Range', 'A1').Text == 'Price'
        if mode == 'range':
            assert order.application.get('Range','B3').Value2 == 750
        if mode == 'rewrite':
            order['B1'] = link
        if mode != 'read':
            order.calculate(True)
        print(mode, first, prices['B1'], order['B1'], order['B3'], order.steps('B3')[-1].value)
        order.save('py-' + mode + '.xlsx')
