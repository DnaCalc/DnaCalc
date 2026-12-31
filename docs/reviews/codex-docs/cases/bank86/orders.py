from dnacalc import Engine, Missing
from collections import Counter
for locale in ['en-US','de-DE','en-GB','fr-FR','en-ZA','ja-JP','fi-FI']:
    with Engine(locale=locale) as engine:
        first = engine.new_workbook()
        dec, group = first.application.DecimalSeparator, first.application.ThousandsSeparator
        first.close()
        counts=Counter()
        for kind,order in enumerate(('mdy','dmy','ymd','myd','dym','ydm'),3):
            rows=[]
            for char in ['/','-','.', ' ', '']:
                for day, month, year in [('31','12','2026'),('12','10','2026'),('01','01','2027')]:
                    raw=char.join(dict(d=day,m=month,y=year)[i] for i in order)
                    rows.append("0012|"+raw+"|250"+dec+"00")
            for opt,tag in [([], 'default'),([dec], 'decimal'),([Missing,group], 'group'),([dec,group],'both')]:
                book=engine.new_workbook()
                cells=lambda a:book.application.get("Range",a)
                book["A1:A15"]=rows
                book["D16"]='=SUMIF(C1:C15,"<"&DATE(2027,1,1),D1:D15)'
                cells("A1:A15").call("TextToColumns",cells('B1'),1,1,False,False,False,False,False,True,'|',[[1,2],[2,kind],[3,1]],*opt)
                book.calculate(True)
                for ref,paid,amount in book['B1:D15']:
                    assert ref=='0012' and amount==250, (locale,order,tag,dec,ref,paid,amount)
                    counts[(tag,type(paid).__name__)]+=1
                assert book["D16"]==(2500 if not opt else 0),(locale,order,tag,book["D16"],book['B1:D15'])
                book.close()
        print(locale,dec,counts)
