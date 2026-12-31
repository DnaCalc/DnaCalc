from dnacalc import Engine
from decimal import Decimal
def test(loc):
 with Engine(locale=loc) as e:
  n=0
  for use_fixed in [True,False]:
   for start in ['A1','A23','C4','H13',None]:
    for place_first in [True,False]:
     tax=e.formula('=IF(B1>Limit, (B1-Limit)*Rate, 0)')
     if start and place_first:tax.place(start)
     tax['Rates!B2:J3']=[[370500,450000,380000,390000,400000,420000,430000,440000,460000],[.31,.20,.18,.17,.15,.14,.13,.12,.11]]
     col='$C' if use_fixed else 'C'
     tax.name('Limit','=Rates!'+col+'$2')
     tax.name('Rate','=Rates!'+col+'$3')
     if start and not place_first:tax.place(start)
     for income in (325000,375000,399000,450000,460000,520000,735000,1500000):
      tax['B1']=income
      j=1 if use_fixed else ord(start[0])-64 if start else 0
      limit=[370500,450000,380000,390000,400000,420000,430000,440000,460000][j]
      pct=[31,20,18,17,15,14,13,12,11][j]
      expected=Decimal(max(income-limit,0))*pct/100
      used=chr(66+j)
      reads=['Sheet1!B1','Rates!'+used+'2']+(['Rates!'+used+'3'] if income>limit else [])
      assert abs(float(expected)-tax.value)<1e-7
      assert tax.reads==reads,(tax.reads,reads)
      assert not tax.problems
      n+=1
  print(loc,n,'matched')
for loc in ['en-US','en-ZA','de-DE','fr-FR','ja-JP','pt-BR']:test(loc)
