from dnacalc import Engine
from collections import Counter
from itertools import product
stats=Counter()
for start,top,criterion,unique in product([9,25,100,1000],['A1','B1','C1','D1'],['East','South'],[True,False]):
 with Engine() as e:
  b=e.new_workbook()
  r=lambda key:b.application.get("Range",key)
  source=f'A{start}:C{start+4}'
  b[source]=[['Branch','Order','Charge'],['West','Tea',100],['West','Milk',700],['East','Coffee',200],['East','Bread',300]]
  b["G1:G2"]=['Branch',criterion]
  b.calculate(True)
  r(source).call('AdvancedFilter',2,r('G1:G2'),r(top),unique)
  b.calculate(True)
  row=b[f'A{start+4}:C{start+4}'][0]
  keep=ord(top[0])-65
  assert row==['East','Bread',300][:keep]+[None]*(3-keep),(start,top,criterion,row)
  stats[keep]+=1
print(stats)
