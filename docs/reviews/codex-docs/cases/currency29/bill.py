from dnacalc import Engine
with Engine() as e:
    book=e.new_workbook()
    book['A1:B3']=[['Bill',1200],['Paid',0],['Due',None]]
    book['B3']='=B1-SUM(B2)'
    book['A4']='Statement'
    book['B4']='=DOLLAR(B3,2)'
    book['A5']='Payments'
    book['B5']='=COUNT(B2)'
    book.application.get('Range','A1:B5').ColumnWidth=21
    book.calculate(True)
    book.save('bill.xlsx')
