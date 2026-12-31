from zipfile import ZipFile,ZIP_DEFLATED
import dnacalc
with dnacalc.Engine() as e:
 b=e.new_workbook();b["A1:C2"]=[["Add","Balance","Memo"],[0,0,"Monday"]];b.save("start.xlsx")
with ZipFile("start.xlsx") as src,ZipFile("book.xlsx","w",ZIP_DEFLATED) as dst:
 for name in src.namelist():
  data=src.read(name)
  if name=='xl/workbook.xml': data=data.replace(b'<calcPr ',b'<calcPr calcMode="auto" iterate="1" iterateCount="1" ')
  if name=='xl/worksheets/sheet1.xml':data=data.replace(b'<c r="B2"><v>0</v>',b'<c r="B2"><f>B2+A2</f><v>0</v>')
  dst.writestr(name,data)
with dnacalc.Engine() as e:
 b=e.open_workbook("book.xlsx");print(b['B2']); b.enter("A2","125");print(b['B2']);b.save("p.xlsx")
