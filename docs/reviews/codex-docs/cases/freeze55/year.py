from datetime import date,timedelta
from dnacalc import Engine

days = [date(2028,1,1)+timedelta(days=i) for i in range(366)]
base = date(1899,12,30)
cutoff = date(2028,3,31)
for locale in ("en-GB","en-AU","en-US"):
    with Engine(locale=locale) as e:
        b=e.new_workbook()
        fmt="%m/%d/%Y" if locale=="en-US" else "%d/%m/%Y"
        b["A1:A366"]=[d.strftime(fmt) for d in days]
        dates=b.application.get("Range","A1:A366")
        dates.Value2=dates.Value2
        for i,d in enumerate(days,1):
            b.enter(f"B{i}",d.strftime(fmt))
        b.calculate(True)
        b.save(locale+".xlsx")
    with Engine(locale=locale) as e:
        b=e.open_workbook(locale+".xlsx")
        changed=text=early=late=0
        for d,(a,v) in zip(days,b["A1:B366"]):
            assert v==(d-base).days
            if isinstance(a,str):
                assert a==d.strftime(fmt)
                text+=1
            else:
                actual=base+timedelta(days=a)
                changed+=actual!=d
                early+=actual<=cutoff<d
                late+=d<=cutoff<actual
        print(locale,changed,text,early,late)
