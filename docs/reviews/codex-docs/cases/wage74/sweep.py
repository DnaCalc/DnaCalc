from dnacalc import Engine,ExcelError
from itertools import permutations
from collections import Counter
for scope in ['book','sheet']:
 for action in ['none','rename','insert','bottom','cut','delete','column','addsheet','clear','style','data','comment','addname']:
  out=Counter()
  for order in permutations(['LastWeek','HoursWorked','PayRate']):
   with Engine() as e:
    b=e.new_workbook();a=b.application;s=a.ActiveSheet
    b['A1:D2']=[['Job','Hours','Rate','Last'],['Pack',6,75,450]]
    names=(s if scope=='sheet' else a.ActiveWorkbook).Names
    for name in order:
     names.call('Add',name,'=Sheet1!$'+{'LastWeek':'D','PayRate':'C','HoursWorked':'B'}[name]+'$2')
    hr=names.get('Item','HoursWorked')
    rate=names.get('Item','PayRate')
    old=names.get('Item','LastWeek')
    old.call('Delete')
    if action=='rename':s.Name='Friday'
    if action=='insert':a.get('Range','A1').EntireRow.call('Insert')
    if action=='bottom':a.get('Range','A40').EntireRow.call('Insert')
    if action=='cut':a.get('Range','A1:D2').call('Cut',a.get('Range','A15'))
    if action=='delete':a.get('Range','A40').EntireRow.call('Delete')
    if action=='column':a.get('Range','D1').EntireColumn.call('Delete')
    if action=='addsheet':a.ActiveWorkbook.Worksheets.call('Add')
    if action=='clear':a.get('Range','D2').call('ClearContents')
    if action=='style':a.get('Range','B2').Font.Bold=True
    if action=='data':b['B2']=6
    if action=='comment':a.get('Range','B2').call('AddComment','check')
    if action=='addname':names.call('Add','NewDay','=Sheet1!$D$2')
    try:
     assert names.get('Item','HoursWorked').RefersToRange.Value2==6
     out[hr.Name.split('!')[-1]]+=1
    except ExcelError:out['refused']+=1
  print(scope,action,dict(out))
