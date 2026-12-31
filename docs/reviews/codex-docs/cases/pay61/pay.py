from dnacalc import Engine, Missing

with Engine() as engine:
    book = engine.new_workbook()
    book['A1:B4'] = [['Order', 'Amount'], ['Red', 75], ['Blue', 250], ['Gold', 330]]
    book['C1:C7'] = ['Approve', 'Limit', 'Rows', 'By rows', 'Inline', 'Zero', 'Outside']
    book['D1:D2'] = [False, 2]
    count = 'IF(D1,D2,)'
    book['D3'] = '=' + count
    for address, rows in [('D4', 'D3'), ('D5', count), ('D6', 'IF(D1,D2,0)')]:
        book[address] = '=IFERROR(SUM(TAKE(B2:B4,' + rows + ',1)),0)'
    book['D7'] = '=IF(D1,SUM(TAKE(B2:B4,D2,1)),0)'
    book.application.get('Range','A1:D7').ColumnWidth = 13

    for approve, name in [(False,'orders'), (True,'approved'), (False,'stopped')]:
        book['D1'] = approve
        book.calculate(True)
        print(name, book['D1:D7'])
        sub = book.part('D5', count)
        traced = next(s.value for s in book.steps('D5') if s.text == count)
        root = next(s.value for s in book.steps('D3') if s.depth == 0)
        print('Count in part, steps and own steps', sub, traced, root)
        amounts = book['B2:B4']
        for rows in [book['D3'], sub, traced]:
            taken = engine.TAKE(amounts, rows, 1)
            print(rows, taken, engine.IFERROR(engine.SUM(taken), 0))
        assert (traced is Missing) == (not approve)
        book.save(name + '.xlsx')
