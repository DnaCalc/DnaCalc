from dnacalc import Engine

for case, address, end in [('inside','A4',4),('shorter','A4',3),('below','A5',4)]:
    text = f'=SUM(A1:A{end})*B1'
    file = 'py-'+case+'.xlsx'
    with Engine() as engine:
        total = engine.formula(text)
        total['A1:A3'] = [1,2,3]
        total['B1'] = 10
        total.place(address)
        print(case, address, total.problems, total.value, total.reads)
        book = engine.new_workbook()
        book['A1:A3'] = [1,2,3]
        book['B1'] = 10
        book['B2'] = 'Preview'
        book['C2'] = total.value
        book['B3'] = 'Bill'
        book[address] = text
        book['C3'] = '='+address
        print('First',book[address],book['C3'],book.why(address))
        book.calculate(True)
        print('Full',book[address],book['C3'])
        print('Last step',book.steps(address)[-1])
        book.save(file)
    with Engine() as check:
        copy = check.open_workbook(file)
        copy.calculate(True)
        print('Reopened',copy['C2:C3'])
