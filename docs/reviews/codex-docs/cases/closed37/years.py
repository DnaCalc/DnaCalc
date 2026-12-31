"""Check a 30-year monthly schedule under both workbook calendars."""
from calendar import monthrange
from datetime import date
from dnacalc import Engine

for epoch in [date(1899,12,30),date(1904,1,1)]:
    with Engine(date_1904=epoch.year==1904,locale="en-US") as engine:
        book=engine.new_workbook()
        app=book.application
        app.ActiveWorkbook.Date1904=epoch.year==1904
        app.get("Range","A1:E1").ColumnWidth=20
        book["A1:E1"]=[["Entry","Shown","Four digits","Serial","Original year"]]
        counts=[0,0,0]
        for j in range(360):
            year,m=divmod(j,12)
            year+=2027
            m+=1
            day=date(year,m,monthrange(year,m)[1])
            row=str(j+2)
            book.enter("A"+row,day.strftime("%d %b %Y"))
            ref=app.get("Range","A"+row)
            book.enter("B"+row,ref.Text)
            book.enter("C"+row,engine.TEXT(book["A"+row],"dd-mmm-yyyy"))
            book["D"+row]=ref.Value2
            book["E"+row]=year
            source,*copies=book["A"+row+":D"+row][0]
            assert source==(day-epoch).days
            for k,num in enumerate(copies):
                if num!=source:
                    assert num==(day.replace(year=year-100)-epoch).days
                    counts[k]+=1
        print(epoch,counts)
