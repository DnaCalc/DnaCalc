from dnacalc import Engine
from pathlib import Path
from itertools import product
rows=range(6)
sales=[[15,50,25],[35,5,75],[65,50,100],[120,85,75],[10,5,90],[25,10,150]]
base=sum(sum(x) for x in sales)
for fn,code in [('SUBTOTAL','9'),('SUBTOTAL','109'),('AGGREGATE','9,1')]:
 for mask in range(64):
  with Engine() as e:
   b=e.new_workbook()
   for i in rows:
    r=i*4+2
    b[f'B{r}:B{r+2}']=sales[i]
    if (mask>>i)&1:b[f'B{r+3}']=f'={fn}({code},B{r}:B{r+2})'
   b['B27']=f'={fn}({code},B2:B25)'
   b.calculate(True)
   b.save('Source.xlsx')
  with Engine() as e:
   b=e.open_workbook('Source.xlsx')
   b.calculate(True)
   c=e.new_workbook()
   c['A1']=f"={fn}({code},'[Source.xlsx]Sheet1'!B2:B25)"
   c['A2']="='[Source.xlsx]Sheet1'!B27"
   c.calculate(True)
   double=sum(sum(sales[i]) for i in rows if (mask>>i)&1)
   if b['B27']!=base or c['A1']!=base+double or c['A2']!=base:
    print('other',fn,code,mask,b['B27'],c['A1'],c['A2'],base,double)
 print(fn,code,base,flush=True)
