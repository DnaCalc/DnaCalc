import dnacalc
from zipfile import ZipFile
from xml.etree import ElementTree as ET

for src,target,new,output in [("estimate","Approved",160,"py-approved"),
                              ("approved","Estimate",110,"py-estimate")]:
    with dnacalc.Engine() as e:
        b=e.open_workbook(src+".xlsx")
        a=b.application
        print("Initial",a.ActiveSheet.Name,a.get("Range","B2").Value2)
        a.ActiveWorkbook.get("Worksheets",target).call("Activate")
        a.get("Range","B2").Value2=new
        print("Saving",a.ActiveSheet.Name,a.get("Range","B2").Value2)
        b.save(output+".xlsx")
    with ZipFile(output+".xlsx") as z:
        print("Stored activeTab",ET.fromstring(z.read("xl/workbook.xml")).find(".//{*}workbookView").get("activeTab"))
    with dnacalc.Engine() as e:
        b=e.open_workbook(output+".xlsx")
        a=b.application
        print("Reopened",a.ActiveSheet.Name,a.get("Range","B2").Value2,
              "Estimate",b["Estimate!B2"],"Approved",b["Approved!B2"])
