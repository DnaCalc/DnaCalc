#!/usr/bin/env python3
"""Writes look.xlsx (own work, dc-a5pyx): cell looks the worksheet grid paints, saved on its second sheet with
the cells C2:E4 selected there and B5 selected on the first.
Run: python3 -I make-look.py look.xlsx"""
import sys, zipfile

MAIN = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"'
RELS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'

def edges(line):
    return "".join(f'<{side} style="{line}"><color rgb="FF154C94"/></{side}>' for side in ("left", "right", "top", "bottom"))

font = lambda size: f'<font><sz val="{size}"/><name val="Calibri"/></font>'
xf = lambda font=0, fill=0, border=0, align="": (
    f'<xf numFmtId="0" fontId="{font}" fillId="{fill}" borderId="{border}" xfId="0" applyFont="1" applyFill="1" applyBorder="1"'
    + (f' applyAlignment="1"><alignment {align}/></xf>' if align else "/>"))
STYLES = [xf(), xf(font=1), xf(border=1), xf(border=2), xf(fill=2), xf(fill=3),
          xf(align='textRotation="45"'), xf(align='textRotation="255"'), xf(align='wrapText="1"')]
styles = (f'{HEAD}<styleSheet {MAIN}><fonts count="2">{font(11)}{font(24)}</fonts>'
          '<fills count="4"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill>'
          '<fill><patternFill patternType="lightGrid"><fgColor rgb="FF154C94"/><bgColor rgb="FFFFF0CC"/></patternFill></fill>'
          '<fill><gradientFill degree="0"><stop position="0"><color rgb="FFFFFFFF"/></stop>'
          '<stop position="1"><color rgb="FF154C94"/></stop></gradientFill></fill></fills>'
          f'<borders count="3"><border/><border>{edges("thick")}</border><border>{edges("dashDot")}</border></borders>'
          f'<cellStyleXfs count="1">{xf()}</cellStyleXfs><cellXfs count="{len(STYLES)}">{"".join(STYLES)}</cellXfs>'
          '<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>')

def sheet(cells, active, area, chosen):
    rows = {}
    for (row, column), (style, text) in sorted(cells.items()):
        rows.setdefault(row, []).append(
            f'<c r="{column}{row}" s="{style}" t="inlineStr"><is><t>{text}</t></is></c>' if text else f'<c r="{column}{row}" s="{style}"/>')
    data = "".join(f'<row r="{row}"' + (' ht="45" customHeight="1"' if row == 12 else "") + f'>{"".join(found)}</row>' for row, found in rows.items())
    return (f'{HEAD}<worksheet {MAIN}><sheetViews><sheetView{" tabSelected=\"1\"" if chosen else ""} workbookViewId="0">'
            f'<selection activeCell="{active}" sqref="{area}"/></sheetView></sheetViews>'
            f'<sheetFormatPr defaultRowHeight="15"/><sheetData>{data}</sheetData></worksheet>')

look = {(1, "A"): (1, "Big"), (2, "A"): (0, "Normal"), (6, "B"): (2, "Thick"), (8, "B"): (3, "Dashes"), (6, "E"): (4, "Grid"),
        (8, "E"): (5, "Shade"), (12, "A"): (6, "Up"), (12, "C"): (7, "On"), (14, "A"): (8, "two or three lines of text")}
parts = {
    "[Content_Types].xml": f'{HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="xml" ContentType="application/xml"/>'
        + "".join(f'<Override PartName="/xl/{name}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.{kind}+xml"/>'
                  for name, kind in (("workbook", "sheet.main"), ("styles", "styles"), ("worksheets/sheet1", "worksheet"), ("worksheets/sheet2", "worksheet")))
        + "</Types>",
    "_rels/.rels": f'{HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        f'<Relationship Id="rId1" Type="{RELS}/officeDocument" Target="xl/workbook.xml"/></Relationships>',
    "xl/workbook.xml": f'{HEAD}<workbook {MAIN} xmlns:r="{RELS}"><bookViews><workbookView activeTab="1"/></bookViews><sheets>'
        '<sheet name="Other" sheetId="1" r:id="rId1"/><sheet name="Look" sheetId="2" r:id="rId2"/></sheets></workbook>',
    "xl/_rels/workbook.xml.rels": f'{HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        f'<Relationship Id="rId1" Type="{RELS}/worksheet" Target="worksheets/sheet1.xml"/>'
        f'<Relationship Id="rId2" Type="{RELS}/worksheet" Target="worksheets/sheet2.xml"/>'
        f'<Relationship Id="rId3" Type="{RELS}/styles" Target="styles.xml"/></Relationships>',
    "xl/styles.xml": styles,
    "xl/worksheets/sheet1.xml": sheet({(5, "B"): (0, "Here")}, "B5", "B5", False),
    "xl/worksheets/sheet2.xml": sheet(look, "C2", "C2:E4", True),
}
with zipfile.ZipFile(sys.argv[1], "w", zipfile.ZIP_DEFLATED) as out:
    for name, body in parts.items():
        out.writestr(zipfile.ZipInfo(name, (2026, 12, 22, 0, 0, 0)), body, zipfile.ZIP_DEFLATED)
