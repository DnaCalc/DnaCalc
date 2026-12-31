from dnacalc import Engine
import sys
for file in ['receipts','underscore','example']:
 with Engine() as e:
  b=e.open_workbook(file+'.xlsx')
  try:
   b.application.get("Range","B2:B7").call("FlashFill")
   print(file,b['B2:B7'],b['C8:D8'])
   b.save(file+'-python.xlsx')
  except Exception as x:print(file,str(x)[:185])
