from dnacalc import Engine
with Engine() as e:
    b=e.new_workbook()
    b['A1:D1']=[['Units','Due','Paid','Balance']]
    b['A2:A3']=[2,6]
    for i in [2,3]:
        b[f'B{i}']=f'=$A{i}*75'
        b[f'D{i}']=f'=B{i}-C{i}'
    b['A4']='Total'
    for c in 'BCD':
        b[c+'4']=f'=SUM({c}2:{c}3)'
    b.application.get('Range','A1:D4').ColumnWidth=13
    b.calculate(True)
    b.save('invoice.xlsx')
