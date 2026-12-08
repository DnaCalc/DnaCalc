#!/usr/bin/env python3
"""Writes form-controls.xlsx (own work, dc-zjsg.8): one sheet "Controls" holding the nine legacy form controls the way
Excel 2010 and later stores them: the worksheet's `controls` (each `control` with its `controlPr` anchor, in an
mc:AlternateContent whose Fallback has no anchor), one ctrlProp part each (`formControlPr` with the control's type,
linked cell, input range, value, limits), a hidden DrawingML shape each in the drawing part (`a14:compatExt`, the
caption as its text), and the legacy VML shapes. Values: B2 TRUE (the check box), B3 2 (the second option button), B4 3
(the list box), B5 30 (the scroll bar), B6 5 (the spinner), B7 2 (the combo box); D2:D5 the list items. Two more
option buttons (dw2, dc-zjsg.8) sit inside the group box, a group of their own linked to B8 (2: the second).

With a second path it also writes activex-controls.xlsx (dz1, dc-zjsg.8): one sheet "ActiveX" holding one ActiveX
command button the way Excel 2010 and later stores one: the worksheet's `control` (in an mc:AlternateContent whose
Fallback has no anchor) whose relationship names the ActiveX part `xl/activeX/activeX1.xml` (its persisted binary
beside it), its `controlPr` anchor (B3:D5) and image (a 4x2 PNG), and the legacy VML shape showing that image.
With a third path it also writes activex-linked.xlsx (dz2, dc-zjsg.8): activex-controls.xlsx plus an ActiveX combo box
(ComboBox1, B7:D8) whose linked cell and list range are its `controlPr`'s `linkedCell="B2"` and `listFillRange="D2:D5"`,
where Excel writes an ActiveX control's (176 and 64 of 1,818 controlPr in 300 corpus files with ActiveX parts; never in
the ActiveX part itself).
Run: python3 -I make-form-controls.py form-controls.xlsx [activex-controls.xlsx [activex-linked.xlsx]]"""
import re, struct, sys, zipfile, zlib

R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
EMU = 9525
# name, objectType, (col, row) from, (col, row) to, ctrlProp attributes, caption
controls = [
    ("Button 1", "Button", (6, 1), (8, 3), '', "Run"),
    ("Check Box 2", "CheckBox", (6, 4), (8, 5), 'checked="Checked" fmlaLink="$B$2" lockText="1" noThreeD="1"', "Include tax"),
    ("Option Button 3", "Radio", (6, 6), (8, 7), 'fmlaLink="$B$3" lockText="1" noThreeD="1"', "Monthly"),
    ("Option Button 4", "Radio", (6, 7), (8, 8), 'checked="Checked" lockText="1" noThreeD="1"', "Yearly"),
    ("List Box 5", "List", (9, 1), (11, 6), 'fmlaLink="$B$4" fmlaRange="$D$2:$D$5" noThreeD="1" sel="3" val="0"', ""),
    ("Scroll Bar 6", "Scroll", (9, 7), (12, 8), 'fmlaLink="$B$5" horiz="1" max="100" page="10" val="30"', ""),
    ("Spinner 7", "Spin", (12, 1), (13, 3), 'fmlaLink="$B$6" max="10" min="1" val="5"', ""),
    ("Drop Down 8", "Drop", (12, 4), (14, 5), 'dropLines="4" dropStyle="combo" fmlaLink="$B$7" fmlaRange="$D$2:$D$5" noThreeD="1" sel="2" val="0"', ""),
    ("Group Box 9", "GBox", (5, 10), (9, 15), 'noThreeD="1"', "Options"),
    ("Label 10", "Label", (10, 10), (12, 11), '', "A label"),
    ("Option Button 11", "Radio", (6, 11), (8, 12), 'fmlaLink="$B$8" lockText="1" noThreeD="1"', "Weekly"),
    ("Option Button 12", "Radio", (6, 12), (8, 13), 'checked="Checked" lockText="1" noThreeD="1"', "Daily"),
]
cells = {2: ("B", "1", "b"), 3: ("B", "2", None), 4: ("B", "3", None), 5: ("B", "30", None), 6: ("B", "5", None), 7: ("B", "2", None), 8: ("B", "2", None)}
items = {2: "North", 3: "South", 4: "East", 5: "West"}
rows = []
for r in range(1, 9):
    cs = ""
    if r in cells:
        col, v, t = cells[r]
        cs += f'<c r="{col}{r}" t="b"><v>{v}</v></c>' if t else f'<c r="{col}{r}"><v>{v}</v></c>'
    if r in items:
        cs += f'<c r="D{r}" t="inlineStr"><is><t>{items[r]}</t></is></c>'
    rows.append(f'<row r="{r}">{cs}</row>')

def point(col, row):
    return f"<xdr:col>{col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{row}</xdr:row><xdr:rowOff>0</xdr:rowOff>"

def legacy_state(attrs):
    """The control's state as Excel also writes it into the legacy drawing's ClientData (FmlaLink, FmlaRange, Sel, ...),
    in the order Excel writes them; the dw1 Excel run reported no linked cell for the list box whose VML lacked them."""
    a = dict(re.findall(r'(\w+)="([^"]*)"', attrs))
    out = ""
    if a.get("checked") == "Checked":
        out += "<x:Checked>1</x:Checked>"
    for key, tag in (("fmlaLink", "FmlaLink"), ("fmlaRange", "FmlaRange"), ("sel", "Sel")):
        if key in a:
            out += f"<x:{tag}>{a[key]}</x:{tag}>"
            if key == "sel":
                out += "<x:SelType>Single</x:SelType>"
    for key, tag in (("val", "Val"), ("min", "Min"), ("max", "Max"), ("page", "Page")):
        if key in a and (key != "val" or "fmlaRange" not in a):
            out += f"<x:{tag}>{a[key]}</x:{tag}>"
    if "horiz" in a:
        out += "<x:Horiz/>"
    if "dropStyle" in a:
        out += f"<x:DropStyle>Combo</x:DropStyle>"
    if "dropLines" in a:
        out += f"<x:DropLines>{a['dropLines']}</x:DropLines>"
    return out

sheet_controls = []
drawing = []
vml = []
props = {}
rels = [f'<Relationship Id="rId1" Type="{R}/drawing" Target="../drawings/drawing1.xml"/>',
        f'<Relationship Id="rId2" Type="{R}/vmlDrawing" Target="../drawings/vmlDrawing1.vml"/>']
for i, (name, kind, f, t, attrs, caption) in enumerate(controls):
    shape_id = 1025 + i
    rid = f"rId{3 + i}"
    rels.append(f'<Relationship Id="{rid}" Type="{R}/ctrlProp" Target="../ctrlProps/ctrlProp{i + 1}.xml"/>')
    props[f"xl/ctrlProps/ctrlProp{i + 1}.xml"] = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
        f'<formControlPr xmlns="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" objectType="{kind}" {attrs}/>')
    macro = ' macro="[0]!Button1_Click"' if kind == "Button" else ""
    sheet_controls.append(
        f'<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="x14">'
        f'<control shapeId="{shape_id}" r:id="{rid}" name="{name}"><controlPr defaultSize="0"{macro} autoFill="0" autoLine="0" autoPict="0">'
        f'<anchor moveWithCells="1"><from>{point(*f)}</from><to>{point(*t)}</to></anchor></controlPr></control></mc:Choice>'
        f'<mc:Fallback><control shapeId="{shape_id}" r:id="{rid}" name="{name}"/></mc:Fallback></mc:AlternateContent>')
    body = (f'<xdr:txBody><a:bodyPr vertOverflow="clip" wrap="square" lIns="18288" tIns="18288" rIns="0" bIns="18288" anchor="ctr" upright="1"/><a:lstStyle/>'
            f'<a:p><a:pPr algn="l" rtl="0"><a:defRPr sz="1000"/></a:pPr><a:r><a:rPr lang="en-US" sz="800" b="0" i="0" u="none" strike="noStrike" baseline="0">'
            f'<a:solidFill><a:srgbClr val="000000"/></a:solidFill><a:latin typeface="Segoe UI"/></a:rPr><a:t>{caption}</a:t></a:r></a:p></xdr:txBody>') if caption else ""
    drawing.append(
        '<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" Requires="a14">'
        f'<xdr:twoCellAnchor editAs="oneCell"><xdr:from>{point(*f)}</xdr:from><xdr:to>{point(*t)}</xdr:to><xdr:sp macro="" textlink="">'
        f'<xdr:nvSpPr><xdr:cNvPr id="{shape_id}" name="{name}" hidden="1"><a:extLst><a:ext uri="{{63B3BB69-23CF-44E3-9099-C40C66FF867C}}"><a14:compatExt spid="_x0000_s{shape_id}"/></a:ext>'
        '</a:extLst></xdr:cNvPr><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr bwMode="auto"><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>'
        f'<a:noFill/><a:ln><a:noFill/></a:ln></xdr:spPr>{body}</xdr:sp><xdr:clientData/></xdr:twoCellAnchor></mc:Choice></mc:AlternateContent>')
    vml_kind = {"Button": "Button", "CheckBox": "Checkbox", "Radio": "Radio", "List": "List", "Scroll": "Scroll", "Spin": "Spin",
                "Drop": "Drop", "GBox": "GBox", "Label": "Label"}[kind]
    vml.append(
        f'<v:shape id="_x0000_s{shape_id}" type="#_x0000_t201" style="position:absolute;z-index:{i + 1}" filled="f" stroked="f" o:insetmode="auto">'
        f'<x:ClientData ObjectType="{vml_kind}"><x:Anchor>{f[0]}, 0, {f[1]}, 0, {t[0]}, 0, {t[1]}, 0</x:Anchor><x:AutoFill>False</x:AutoFill>{legacy_state(attrs)}</x:ClientData></v:shape>')

sheet = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
         f'xmlns:r="{R}" xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" '
         'xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><sheetFormatPr defaultRowHeight="15"/><sheetData>' + "".join(rows) + '</sheetData>'
         '<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/><drawing r:id="rId1"/><legacyDrawing r:id="rId2"/>'
         '<controls>' + "".join(sheet_controls) + '</controls></worksheet>')
drawing_xml = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" '
               'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">' + "".join(drawing) + '</xdr:wsDr>')
vml_xml = ('<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel">\r\n'
           ' <o:shapelayout v:ext="edit"><o:idmap v:ext="edit" data="1"/></o:shapelayout><v:shapetype id="_x0000_t201" coordsize="21600,21600" o:spt="201" path="m,l,21600r21600,l21600,xe">'
           '<v:stroke joinstyle="miter"/><v:path shadowok="f" o:extrusionok="f" strokeok="f" fillok="f" o:connecttype="rect"/><o:lock v:ext="edit" shapetype="t"/></v:shapetype>'
           + "".join(vml) + '</xml>')
styles = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="1"><font><sz val="11"/><name val="Calibri"/><family val="2"/><scheme val="minor"/></font></fonts>'
          '<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>'
          '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>'
          '<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>')
CT = "application/vnd.openxmlformats-officedocument"
overrides = "".join(f'<Override PartName="/{p}" ContentType="application/vnd.ms-excel.controlproperties+xml"/>' for p in props)
files = {
    "[Content_Types].xml": '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        f'<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="vml" ContentType="{CT}.vmlDrawing"/>'
        f'<Override PartName="/xl/workbook.xml" ContentType="{CT}.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{CT}.spreadsheetml.worksheet+xml"/>'
        f'<Override PartName="/xl/styles.xml" ContentType="{CT}.spreadsheetml.styles+xml"/><Override PartName="/xl/drawings/drawing1.xml" ContentType="{CT}.drawing+xml"/>' + overrides + '</Types>',
    "_rels/.rels": f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{R}/officeDocument" Target="xl/workbook.xml"/></Relationships>',
    "xl/workbook.xml": f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{R}"><sheets><sheet name="Controls" sheetId="1" r:id="rId1"/></sheets></workbook>',
    "xl/_rels/workbook.xml.rels": f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{R}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{R}/styles" Target="styles.xml"/></Relationships>',
    "xl/styles.xml": styles,
    "xl/worksheets/sheet1.xml": sheet,
    "xl/worksheets/_rels/sheet1.xml.rels": '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + "".join(rels) + '</Relationships>',
    "xl/drawings/drawing1.xml": drawing_xml,
    "xl/drawings/vmlDrawing1.vml": vml_xml,
}
files.update(props)
with zipfile.ZipFile(sys.argv[1], "w", zipfile.ZIP_DEFLATED) as z:
    for name, content in files.items():
        info = zipfile.ZipInfo(name, date_time=(2026, 11, 20, 0, 0, 0))
        info.compress_type = zipfile.ZIP_DEFLATED
        z.writestr(info, content)

if len(sys.argv) < 3:
    sys.exit(0)


def png(width, height, rgb):
    """A plain RGB PNG of one colour."""
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
    raw = b"".join(b"\x00" + bytes(rgb) * width for _ in range(height))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


AX = "http://schemas.microsoft.com/office/2006/activeX"
ax_sheet = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
            f'xmlns:r="{R}" xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" '
            'xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><sheetFormatPr defaultRowHeight="15"/><sheetData>'
            '<row r="1"><c r="A1" t="inlineStr"><is><t>ActiveX</t></is></c></row></sheetData>'
            '<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/><legacyDrawing r:id="rId1"/>'
            '<controls><mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="x14">'
            '<control shapeId="1025" r:id="rId2" name="CommandButton1"><controlPr defaultSize="0" autoLine="0" r:id="rId3">'
            f'<anchor moveWithCells="1"><from>{point(1, 2)}</from><to>{point(3, 4)}</to></anchor></controlPr></control></mc:Choice>'
            '<mc:Fallback><control shapeId="1025" r:id="rId2" name="CommandButton1"/></mc:Fallback></mc:AlternateContent></controls></worksheet>')
ax_vml = ('<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel">\r\n'
          ' <o:shapelayout v:ext="edit"><o:idmap v:ext="edit" data="1"/></o:shapelayout><v:shapetype id="_x0000_t75" coordsize="21600,21600" o:spt="75" o:preferrelative="t" '
          'path="m@4@5l@4@11@9@11@9@5xe" filled="f" stroked="f"><v:stroke joinstyle="miter"/><v:path o:extrusionok="f" gradientshapeok="t" o:connecttype="rect"/>'
          '<o:lock v:ext="edit" aspectratio="t"/></v:shapetype>'
          '<v:shape id="CommandButton1" o:spid="_x0000_s1025" type="#_x0000_t75" style="position:absolute;margin-left:48pt;margin-top:30pt;width:96pt;height:30pt;z-index:1">'
          '<v:imagedata o:relid="rId1" o:title=""/><x:ClientData ObjectType="Pict"><x:SizeWithCells/><x:Anchor>1, 0, 2, 0, 3, 0, 4, 0</x:Anchor>'
          '<x:CF>Pict</x:CF><x:AutoPict/></x:ClientData></v:shape></xml>')
rels_head = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
ax_files = {
    "[Content_Types].xml": '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        f'<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="vml" ContentType="{CT}.vmlDrawing"/>'
        '<Default Extension="png" ContentType="image/png"/><Default Extension="bin" ContentType="application/vnd.ms-office.activeX"/>'
        f'<Override PartName="/xl/workbook.xml" ContentType="{CT}.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{CT}.spreadsheetml.worksheet+xml"/>'
        f'<Override PartName="/xl/styles.xml" ContentType="{CT}.spreadsheetml.styles+xml"/><Override PartName="/xl/activeX/activeX1.xml" ContentType="application/vnd.ms-office.activeX+xml"/></Types>',
    "_rels/.rels": files["_rels/.rels"],
    "xl/workbook.xml": files["xl/workbook.xml"].replace('name="Controls"', 'name="ActiveX"'),
    "xl/_rels/workbook.xml.rels": files["xl/_rels/workbook.xml.rels"],
    "xl/styles.xml": styles,
    "xl/worksheets/sheet1.xml": ax_sheet,
    "xl/worksheets/_rels/sheet1.xml.rels": rels_head + f'<Relationship Id="rId1" Type="{R}/vmlDrawing" Target="../drawings/vmlDrawing1.vml"/>'
        f'<Relationship Id="rId2" Type="{R}/control" Target="../activeX/activeX1.xml"/><Relationship Id="rId3" Type="{R}/image" Target="../media/image1.png"/></Relationships>',
    "xl/drawings/vmlDrawing1.vml": ax_vml,
    "xl/drawings/_rels/vmlDrawing1.vml.rels": rels_head + f'<Relationship Id="rId1" Type="{R}/image" Target="../media/image1.png"/></Relationships>',
    "xl/activeX/activeX1.xml": '<?xml version="1.0" encoding="UTF-8" standalone="no"?>\n'
        f'<ax:ocx xmlns:ax="{AX}" xmlns:r="{R}" ax:classid="{{D7053240-CE69-11CD-A777-00DD01143C57}}" ax:persistence="persistStreamInit" r:id="rId1"/>',
    "xl/activeX/_rels/activeX1.xml.rels": rels_head + '<Relationship Id="rId1" Type="http://schemas.microsoft.com/office/2006/relationships/activeXControlBinary" '
        'Target="activeX1.bin"/></Relationships>',
}
ax_binary = {"xl/activeX/activeX1.bin": bytes(range(16)), "xl/media/image1.png": png(4, 2, (0x20, 0x60, 0xA0))}
with zipfile.ZipFile(sys.argv[2], "w", zipfile.ZIP_DEFLATED) as z:
    for name, content in list(ax_files.items()) + list(ax_binary.items()):
        info = zipfile.ZipInfo(name, date_time=(2026, 12, 8, 0, 0, 0))
        info.compress_type = zipfile.ZIP_DEFLATED
        z.writestr(info, content)
if len(sys.argv) > 3:
    combo_control = ('<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="x14">'
                     '<control shapeId="1026" r:id="rId4" name="ComboBox1"><controlPr defaultSize="0" autoLine="0" linkedCell="B2" '
                     f'listFillRange="D2:D5" r:id="rId5"><anchor moveWithCells="1"><from>{point(1, 6)}</from><to>{point(3, 7)}</to></anchor>'
                     '</controlPr></control></mc:Choice><mc:Fallback><control shapeId="1026" r:id="rId4" name="ComboBox1"/></mc:Fallback>'
                     '</mc:AlternateContent>')
    combo_vml = ('<v:shape id="ComboBox1" o:spid="_x0000_s1026" type="#_x0000_t75" style="position:absolute;margin-left:48pt;margin-top:90pt;'
                 'width:96pt;height:15pt;z-index:2"><v:imagedata o:relid="rId1" o:title=""/><x:ClientData ObjectType="Pict"><x:SizeWithCells/>'
                 '<x:Anchor>1, 0, 6, 0, 3, 0, 7, 0</x:Anchor><x:CF>Pict</x:CF><x:AutoPict/></x:ClientData></v:shape>')
    linked = dict(ax_files)
    linked["xl/worksheets/sheet1.xml"] = ax_sheet.replace("</mc:AlternateContent></controls>", "</mc:AlternateContent>" + combo_control + "</controls>")
    linked["xl/drawings/vmlDrawing1.vml"] = ax_vml.replace("</v:shape></xml>", "</v:shape>" + combo_vml + "</xml>")
    linked["xl/worksheets/_rels/sheet1.xml.rels"] = ax_files["xl/worksheets/_rels/sheet1.xml.rels"].replace(
        "</Relationships>", f'<Relationship Id="rId4" Type="{R}/control" Target="../activeX/activeX2.xml"/>'
        f'<Relationship Id="rId5" Type="{R}/image" Target="../media/image1.png"/></Relationships>')
    linked["[Content_Types].xml"] = ax_files["[Content_Types].xml"].replace(
        "</Types>", '<Override PartName="/xl/activeX/activeX2.xml" ContentType="application/vnd.ms-office.activeX+xml"/></Types>')
    linked["xl/activeX/activeX2.xml"] = ('<?xml version="1.0" encoding="UTF-8" standalone="no"?>\n'
        f'<ax:ocx xmlns:ax="{AX}" xmlns:r="{R}" ax:classid="{{8BD21D30-EC42-11CE-9E0D-00AA006002F3}}" ax:persistence="persistStreamInit" r:id="rId1"/>')
    linked["xl/activeX/_rels/activeX2.xml.rels"] = ax_files["xl/activeX/_rels/activeX1.xml.rels"].replace("activeX1.bin", "activeX2.bin")
    linked_binary = dict(ax_binary, **{"xl/activeX/activeX2.bin": bytes(range(16, 32))})
    with zipfile.ZipFile(sys.argv[3], "w", zipfile.ZIP_DEFLATED) as z:
        for name, content in list(linked.items()) + list(linked_binary.items()):
            info = zipfile.ZipInfo(name, date_time=(2026, 12, 8, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, content)
