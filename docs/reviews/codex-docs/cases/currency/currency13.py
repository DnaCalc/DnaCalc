import dnacalc,json,subprocess,html,zipfile
from pathlib import Path

def make(label,rule):
    with dnacalc.Engine() as e:
        b=e.new_workbook()
        b["A1:B3"]=[["Order","Quantity"],["Export",4],["Local",2]]
        b["C1"]="Amount"
        for r in [2,3]:
            b[f"C{r}"]=f"=B{r}*75"
        a=b.application
        a.get("Range","A1:C3").ColumnWidth=19
        a.get("Range","C2:C3").NumberFormat='"USD "0.00'
        if not rule:
            a.get("Range","C2").NumberFormat='"EUR "0.00'
        b.save("orders.xlsx")
    result=subprocess.check_output(["dnacalc","skin","bind","orders.xlsx","Sheet1!C2","Sheet1!C3",
                                    "Sheet1!A1:C3","--out","bound.xlsx","--json"])
    sources=[row["bind"] for row in json.loads(result)["bound"]]
    parts=[]
    for i,(name,kind) in enumerate([("Export","value"),("Local","value"),("Orders","data-frame")]):
        parts.append(dict(kind="part",id=name.lower(),component=kind,props=dict(label=name),
                          bind={("rows" if i==2 else "value"):sources[i]}))
    doc=dict(schema="dna.page/1",title="Invoices",input="live",root=dict(kind="stack",children=parts))
    body=json.dumps(doc,indent=2)
    Path("invoices.json").write_text(body+"\n")
    decl='<decls><decl id="00000000-0000-0000-0000-000041505001" view="app" schema="1">'+html.escape(body,quote=False)+'</decl></decls>'
    with zipfile.ZipFile("bound.xlsx") as z,zipfile.ZipFile(label+".xlsx","w",zipfile.ZIP_DEFLATED) as w:
        for n in z.namelist():
            t=z.read(n)
            if n=="customXml/item1.xml":
                t=t.replace(b'</dnaViews>',decl.encode()+b'</dnaViews>')
            if rule and n=="xl/styles.xml":
                dx='<dxfs count="1"><dxf><numFmt numFmtId="181" formatCode="&quot;EUR &quot;0.00"/></dxf></dxfs>'
                assert b'<dxfs' not in t
                t=t.replace(b'</styleSheet>',dx.encode()+b'</styleSheet>')
            if rule and n=="xl/worksheets/sheet1.xml":
                cf='<conditionalFormatting sqref="C2:C3"><cfRule type="expression" dxfId="0" priority="1"><formula>$A2="Export"</formula></cfRule></conditionalFormatting>'
                t=t.replace(b'</sheetData>',b'</sheetData>'+cf.encode())
            w.writestr(n,t)
make("rule",True)
make("direct",False)
