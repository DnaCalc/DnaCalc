from dnacalc import Engine
from collections import Counter
from datetime import date, timedelta
locales={"de-DE":"TT MMMM JJJJ","fr-FR":"jj mmmm aaaa","en-US":"dd mmmm yyyy","en-GB":"dd mmmm yyyy","it-IT":"gg mmmm aaaa","es-ES":"dd mmmm aaaa","nl-NL":"dd mmmm jjjj"}
days=[date(2028,1,1)+timedelta(days=i) for i in range(366)]
keys=[(d-date(1899,12,30)).days for d in days]
cash=[i*17%450+25 for i in range(1,367)]
for loc,fmt in locales.items():
 with Engine(locale=loc) as e:
  bad=Counter()
  other=Counter()
  missed=Counter()
  ok=0
  b=e.new_workbook()
  for n,(d,serial) in enumerate(zip(days,keys),1):
   label=e.TEXT(serial,fmt)
   amt=sum(cash[:n])
   b.enter(f'A{n}',label)
   if e.DATEVALUE(label)!=serial or e.VALUE(label)!=serial or b[f'A{n}']!=serial:
    other[d.month]+=1
    continue
   assert e.SUMIF(keys,'<='+str(serial),cash)==amt
   a=e.SUMIF(keys,'<='+label,cash)
   c=e.COUNTIF(keys,'<='+label)
   s=e.SUMIFS(cash,keys,'<='+label)
   if a==s==amt and c==n:ok+=1
   elif a==c==s==0:bad[d.month]+=1
   else:missed[d.month]+=1
  print(loc,fmt,ok,bad,other,missed,flush=True)
