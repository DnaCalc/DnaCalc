from dnacalc import Engine
import json
for locale in ['en-US','de-DE','fr-FR','fi-FI','en-ZA','nl-NL','it-IT','es-ES']:
 with Engine(locale=locale) as engine:
  @engine.function
  def BALANCE_FOR(amount:float,paid:bool):
   return 0 if paid else amount
  b=engine.new_workbook()
  b['A1:F1']=[['Charge','Paid','Flag','Direct','Word','Digit']]
  raw=[[75+(i*37)%200,i%3==0] for i in range(1,31)]
  data=[[amount,str(flag).upper(),str(int(flag)),flag] for amount,flag in raw]
  b['A2:D31']=data
  for idx in range(2,32):
   b['E'+str(idx)]=f'=BALANCE_FOR(A{idx},IF(B{idx},TRUE,FALSE))'
   b['F'+str(idx)]=f'=BALANCE_FOR(A{idx},VALUE(C{idx}))'
  b['E32']='=SUM(E2:E31)'
  b['F32']='=SUM(F2:F31)'
  expect=[[0,0] if flag else [amount,amount] for amount,flag in raw]
  expect.append([sum(v[0] for v in expect)]*2)
  assert b['E2:F32']==expect
  b.save(locale+'.xlsx')
  print(locale,expect[-1],flush=True)
