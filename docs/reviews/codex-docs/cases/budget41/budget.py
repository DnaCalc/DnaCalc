from dnacalc import Engine
for fmt in ['normal','amount','charge','both']:
 with Engine() as e:
  b=e.new_workbook()
  b['A1:C1']=[['Item','Amount','With tax']]
  b['A2']='New'
  b['A3:C3']=[['Prior',100,115]]
  b['A4']='Total'
  b['B4']='=SUM(B2:B3)'
  b['C4']='=SUM(C2:C3)'
  a=b.application
  a.get('Range','A1:C4').ColumnWidth=17
  if fmt in ['amount','both']:a.get('Range','B2').NumberFormat='@'
  if fmt in ['charge','both']:a.get('Range','C2').NumberFormat='@'
  b.calculate(True)
  b.save(fmt+'.xlsx')
