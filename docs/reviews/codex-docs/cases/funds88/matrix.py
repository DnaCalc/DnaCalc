from itertools import product
from collections import Counter
from dnacalc import Engine,ExcelError, Unsupported
c=Counter()
for axis,wrapped,src1,swapped,control in product(['top','left'],[True,False],[None,'=""','Cash'],[True,False],['unknown','NA','known']):
 with Engine() as e:
  b=e.new_workbook()
  r=lambda a:b.application.get('Range',a)
  src=['Sheet1!R1C1:R2C2','Sheet1!R4C1:R5C2']
  if swapped:src.reverse()
  b['A1:B2']=[['Band','Amount'],['Amount',1200]]
  b['A4:B5']=[['Band','Amount'],['Amount',800]]
  a1,a2=('B1','B4') if axis=='top' else ('A2','A5')
  b[a1]=src1
  price={'unknown':'INDEX(STOCKHISTORY("MSFT",46000),2,2)','NA':'NA()','known':'500'}[control]
  b[a2]='='+('IF('+price+'>300,"Growth","Income")' if wrapped else price)
  b.calculate(True)
  assert (b[a2] is Unsupported)==(control=='unknown')
  try:
   r('D1').call('Consolidate',src,-4157,True,True,False)
   assert b['E2'] in (800,1200,2000)
   verdict='merged' if b['E2']==2000 else 'separate'
  except ExcelError: verdict='refused'
  expected=('merged' if src1!='Cash' and not swapped else 'refused') if control=='unknown' else 'separate'
  assert verdict==expected,(axis,wrapped,src1,swapped,control,b['D1:F3'],verdict)
  c[(axis,control,verdict)]+=1
print(c)
