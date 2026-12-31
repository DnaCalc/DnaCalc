from dnacalc import Engine
from zipfile import ZipFile, ZIP_DEFLATED
from xml.sax.saxutils import quoteattr
from subprocess import check_output
items=[('Discount',.15,'0.0%','0.00'),('Credit',-225,'"Pay "0.00;"Refund "0.00','0.00'),('No charge',0,'0.00;-0.00;"Waived"','0.00'),('Premium',0.275,'0.0%','0.00'),('Recovery',150,'"Pay "0.00;"Refund "0.00','0.00'),('Free',0,'0.00;-0.00;"Waived"','0.00')]
with Engine() as e:
 b=e.new_workbook()
 b['A1:E1']=[['Label','Order','Standard','Local','As text']]
 s=b.application.ActiveSheet
 s.get('Range','A1:E7').ColumnWidth=16
 for i,(text,val,fmt,base) in enumerate(items,2):
  b[f'A{i}:B{i}']=[[text,val]]
  s.get('Range',f'B{i}').NumberFormat=base
 b.save('input.xlsx')
with ZipFile('input.xlsx') as a, ZipFile('book.xlsx','w',ZIP_DEFLATED) as z:
 for k in a.namelist():
  data=a.read(k)
  if k=='xl/styles.xml':
   dxfs='<dxfs count="6">'+''.join(f'<dxf><numFmt numFmtId="{188+i}" formatCode={quoteattr(fmt)}/></dxf>' for i,(_,_,fmt,_) in enumerate(items))+'</dxfs>'
   data=data.replace(b'</styleSheet>',dxfs.encode()+b'</styleSheet>')
  if k=='xl/worksheets/sheet1.xml':
   rules=''.join(f'<conditionalFormatting sqref="B{i+2}"><cfRule type="expression" dxfId="{i}" priority="{i+1}"><formula>$A{i+2}="{text}"</formula></cfRule></conditionalFormatting>' for i,(text,*_) in enumerate(items))
   data=data.replace(b'</sheetData>',b'</sheetData>'+rules.encode())
  z.writestr(k,data)
for loc in ['en-US','de-DE','fi-FI','en-ZA','fr-FR']:
 with Engine(locale=loc) as e:
  b=e.open_workbook('book.xlsx')
  b.calculate(True)
  s=b.application.ActiveSheet
  for i,(text,val,fmt,base) in enumerate(items,2):
   src=s.get('Range',f'B{i}')
   std=s.get('Range',f'C{i}')
   local=s.get('Range',f'D{i}')
   b[f'C{i}:E{i}']=[[src.Value2,src.Value2,src.Text]]
   std.NumberFormat=src.DisplayFormat.NumberFormat
   local.NumberFormatLocal=src.DisplayFormat.NumberFormatLocal
   print(loc,text,src.Text,src.DisplayFormat.NumberFormat,src.DisplayFormat.NumberFormatLocal,std.Text,local.Text)
  b.save(loc+'.xlsx')
 check_output(['dnacalc','print',loc+'.xlsx','--locale',loc,'--out',loc+'.pdf'])
