#!/usr/bin/env python3
"""Writes equations.xlsx (own work, dc-zjsg.9): text boxes with equations as Excel stores them. The anchor, or the group,
holds an mc:AlternateContent; its a14 Choice is the shape with the OMML (a14:m), its Fallback the same shape with each
equation as a line of text.
- 2: an equation on a line of its own (m:oMathPara, to the left);
- 3: two among words (m:oMath), the second red and of 14 points;
- 4: one with a box around a letter (m:borderBox), which DNA Calc does not draw, and bold letters;
- 5: a group of a rectangle (6) and a text box with an equation (7).
Run: python3 -I make-equations.py equations.xlsx"""
import sys, zipfile

M = "http://schemas.openxmlformats.org/officeDocument/2006/math"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
P = "http://schemas.openxmlformats.org/package/2006/relationships"
S = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
CT = "application/vnd.openxmlformats-officedocument"
HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
RED = '<a:solidFill><a:srgbClr val="C00000"/></a:solidFill>'


def r(text, sty="", size=1100, fill=""):
    sty = f'<m:rPr><m:sty m:val="{sty}"/></m:rPr>' if sty else ""
    return f'<m:r>{sty}<a:rPr lang="en-US" sz="{size}" i="1">{fill}<a:latin typeface="Cambria Math"/></a:rPr><m:t>{text}</m:t></m:r>'


def math(body):
    return f'<a14:m><m:oMath xmlns:m="{M}">{body}</m:oMath></a14:m>'


def line(body, jc):
    return f'<a14:m><m:oMathPara xmlns:m="{M}"><m:oMathParaPr><m:jc m:val="{jc}"/></m:oMathParaPr><m:oMath>{body}</m:oMath></m:oMathPara></a14:m>'


def words(text):
    return f'<a:r><a:rPr lang="en-US" sz="1100"/><a:t>{text}</a:t></a:r>'


def fraction(over, under):
    return f"<m:f><m:num>{over}</m:num><m:den>{under}</m:den></m:f>"


def sp(i, row, paragraphs):
    text = "".join(f"<a:p>{p}</a:p>" for p in paragraphs)
    return (f'<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{i}" name="TextBox {i - 1}"/><xdr:cNvSpPr txBox="1"/></xdr:nvSpPr>'
            f'<xdr:spPr><a:xfrm><a:off x="609600" y="{row * 190500}"/><a:ext cx="3048000" cy="571500"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></xdr:spPr>'
            f'<xdr:txBody><a:bodyPr wrap="square"/><a:lstStyle/>{text}</xdr:txBody></xdr:sp>')


def block(i, row, paragraphs, lines):
    return ('<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main">'
            f'<mc:Choice Requires="a14">{sp(i, row, paragraphs)}</mc:Choice><mc:Fallback xmlns="">{sp(i, row, lines)}</mc:Fallback></mc:AlternateContent>')


def anchor(row, body, rows=3):
    return (f'<xdr:oneCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>'
            f'<xdr:ext cx="3048000" cy="{rows * 190500}"/>{body}<xdr:clientData/></xdr:oneCellAnchor>')


# Slanted letters stand in runs of their own: in "+𝑏" as one run, Excel 16.0.20729 loses the 𝑏.
mean = fraction(r("𝑎") + r("+") + r("𝑏"), r("2"))
square = f'<m:sSup><m:e>{r("𝑥", size=1400, fill=RED)}</m:e><m:sup>{r("2", size=1400, fill=RED)}</m:sup></m:sSup>'
boxed = f'{r("𝐱", "b")}{r("=")}<m:borderBox><m:e>{r("𝑦")}</m:e></m:borderBox>'
group = (f'<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="5" name="Group 4"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="609600" y="{17 * 190500}"/><a:ext cx="3048000" cy="1143000"/>'
         f'<a:chOff x="609600" y="{17 * 190500}"/><a:chExt cx="3048000" cy="1143000"/></a:xfrm></xdr:grpSpPr>'
         f'<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="6" name="Rectangle 5"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="609600" y="{17 * 190500}"/><a:ext cx="3048000" cy="571500"/></a:xfrm>'
         '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FFC000"/></a:solidFill></xdr:spPr></xdr:sp>'
         + block(7, 20, [math(mean)], [words("(𝑎+𝑏)/2")]) + '</xdr:grpSp>')
drawing = (HEAD + '<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">'
           + anchor(1, block(2, 1, [line(mean, "left")], [words("(𝑎+𝑏)/2")]))
           + anchor(6, block(3, 6, [words("Above"), words("The mean ") + math(mean) + words(" and the square ") + math(square) + words(".")],
                             [words("Above"), words("The mean ") + words("(𝑎+𝑏)/2") + words(" and the square ") + words("𝑥^2") + words(".")]))
           + anchor(11, block(4, 11, [math(boxed)], [words("𝐱=▭𝑦")]))
           + anchor(17, group, 6) + "</xdr:wsDr>")


def rels(*targets):
    return HEAD + f'<Relationships xmlns="{P}">' + "".join(f'<Relationship Id="rId{n}" Type="{R}/{kind}" Target="{to}"/>' for n, (kind, to) in enumerate(targets, 1)) + "</Relationships>"


def part(name, kind):
    return f'<Override PartName="{name}" ContentType="{CT}.{kind}+xml"/>'


files = {
    "[Content_Types].xml": HEAD + '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
    '<Default Extension="xml" ContentType="application/xml"/>' + part("/xl/workbook.xml", "spreadsheetml.sheet.main") + part("/xl/worksheets/sheet1.xml", "spreadsheetml.worksheet")
    + part("/xl/worksheets/sheet2.xml", "spreadsheetml.worksheet") + part("/xl/drawings/drawing1.xml", "drawing") + "</Types>",
    "_rels/.rels": rels(("officeDocument", "xl/workbook.xml")),
    "xl/workbook.xml": HEAD + f'<workbook xmlns="{S}" xmlns:r="{R}"><sheets><sheet name="Equations" sheetId="1" r:id="rId1"/><sheet name="Empty" sheetId="2" r:id="rId2"/></sheets></workbook>',
    "xl/_rels/workbook.xml.rels": rels(("worksheet", "worksheets/sheet1.xml"), ("worksheet", "worksheets/sheet2.xml")),
    "xl/worksheets/sheet1.xml": HEAD + f'<worksheet xmlns="{S}" xmlns:r="{R}"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><drawing r:id="rId1"/></worksheet>',
    "xl/worksheets/_rels/sheet1.xml.rels": rels(("drawing", "../drawings/drawing1.xml")),
    "xl/worksheets/sheet2.xml": HEAD + f'<worksheet xmlns="{S}"><sheetData/></worksheet>',
    "xl/drawings/drawing1.xml": drawing,
}
with zipfile.ZipFile(sys.argv[1], "w", zipfile.ZIP_DEFLATED) as z:
    for name, text in files.items():
        z.writestr(zipfile.ZipInfo(name), text)
