#!/usr/bin/env python3
"""Writes old-equations.xlsx (own work, dc-zjsg.11): equations of Office's old Equation Editor, embedded objects that show
a metafile, laid out in the file as Excel 2010 and later write them (oleObjects, a legacy drawing, a picture for each).
- sheet "Old": Object 1 shows a WMF as MathType makes it (a mean, with Symbol's sigma and brackets in pieces), Object 2 an
  EMF (a root);
- sheet "Not drawn": Object 1 shows an EMF with a flood fill, which DNA Calc does not draw.
The objects' own data is a few bytes that no program opens: only the pictures matter here.
Run: python3 -I make-old-equations.py old-equations.xlsx"""
import struct, sys, zipfile

R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
P = "http://schemas.openxmlformats.org/package/2006/relationships"
S = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
CT = "application/vnd.openxmlformats-officedocument"
HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'


def shorts(*n):
    return struct.pack(f"<{len(n)}h", *n)


def words(*n):
    return struct.pack(f"<{len(n)}i", *n)


def even(data):
    return data + b"\0" * (len(data) % 2)


def wmf(*records):
    body = b"".join(struct.pack("<IH", len(data) // 2 + 3, kind) + data for kind, data in [*records, (0, b"")])
    most = max(len(data) // 2 + 3 for _, data in records)
    return struct.pack("<HHHIHIH", 1, 9, 0x300, 9 + len(body) // 2, 8, most, 0) + body


def w_font(face, charset, italic=0):
    return 0x02FB, shorts(-384, 0, 0, 0, 400) + bytes([italic, 0, 0, charset, 0, 0, 0, 0]) + even(face + b"\0")


def w_text(x, y, text):
    return 0x0521, shorts(len(text)) + even(text) + shorts(y, x)


# 32 units to the point. Fonts take places 1 and 2 of the table, the pen place 0.
mean = wmf(
    (0x020B, shorts(0, 0)), (0x020C, shorts(1300, 3000)), (0x0102, shorts(1)), (0x012E, shorts(24)),
    (0x02FA, shorts(0, 16, 0, 0, 0)), (0x012D, shorts(0)), (0x0214, shorts(650, 1300)), (0x0213, shorts(650, 2150)),
    w_font(b"Symbol", 2), (0x012D, shorts(1)), w_text(60, 740, b"s"), w_text(480, 740, b"="), w_text(1560, 500, b"+"),
    w_text(1000, 440, b"\xe6"), w_text(1000, 908, b"\xe8"), w_text(2250, 440, b"\xf6"), w_text(2250, 908, b"\xf8"),
    w_font(b"Times New Roman", 0, 1), (0x012D, shorts(2)), w_text(1310, 500, b"a"), w_text(1880, 500, b"b"), w_text(1640, 1080, b"2"),
)


def emf(*records):
    """100 by 40 pixels, at 10 to the millimetre."""
    end = (14, words(0, 0, 20))
    body = b"".join(struct.pack("<II", kind, len(data) + 8) + data for kind, data in [*records, end])
    head = words(1, 108, 0, 0, 99, 39, 0, 0, 1000, 400, 0x464D4520, 0x10000, 108 + len(body), len(records) + 2, 2, 0, 0, 0, 1000, 400, 100, 40, 0, 0, 0, 100000, 40000)
    return head + body


def e_font(index, face):
    return 82, words(index, -20, 0, 0, 0, 400, 0, 0) + face.encode("utf-16le").ljust(64, b"\0")


def e_text(x, y, text, *advances):
    data = text.encode("utf-16le")
    data += b"\0" * (-len(data) % 4)
    return 84, words(0, 0, 0, 0, 1, 0, 0, x, y, len(text), 76, 0, 0, 0, -1, -1, 76 + len(data)) + data + words(*advances)


root = emf(
    (18, words(1)), (22, words(24)), (38, words(1, 0, 1, 0, 0)), (37, words(1)),
    (87, words(0, 0, 0, 0, 5) + shorts(40, 24, 44, 22, 50, 34, 56, 6, 96, 6)),
    e_font(2, "Times New Roman"), (37, words(2)), e_text(4, 29, "y", 9), e_text(60, 29, "x+1", 9, 13, 10),
    e_font(3, "Symbol"), (37, words(3)), e_text(20, 29, "\uf03d", 11),
)
flooded = emf((27, words(0, 0)), (54, words(50, 20)), (53, words(5, 5, 0, 0)))


def ole(shape, data, picture, row, rows, columns):
    def end(name, column, line):
        return f"<{name}><xdr:col>{column}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{line}</xdr:row><xdr:rowOff>0</xdr:rowOff></{name}>"
    return ('<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="x14">'
            f'<oleObject progId="Equation.3" shapeId="{shape}" r:id="{data}"><objectPr defaultSize="0" autoPict="0" r:id="{picture}"><anchor moveWithCells="1">'
            f'{end("from", 1, row)}{end("to", 1 + columns, row + rows)}</anchor></objectPr></oleObject></mc:Choice>'
            f'<mc:Fallback><oleObject progId="Equation.3" shapeId="{shape}" r:id="{data}"/></mc:Fallback></mc:AlternateContent>')


def sheet(objects):
    return (HEAD + f'<worksheet xmlns="{S}" xmlns:r="{R}" xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing"><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData>'
            f'<legacyDrawing r:id="rId1"/><oleObjects>{"".join(objects)}</oleObjects></worksheet>')


def vml(*shapes):
    body = "".join(f'<v:shape id="_x0000_s{shape}" type="#_x0000_t75" style="position:absolute"><v:imagedata o:relid="rId{n}" o:title=""/>'
                   f'<x:ClientData ObjectType="Pict"><x:SizeWithCells/><x:Anchor>1, 0, {row}, 0, {1 + columns}, 0, {row + rows}, 0</x:Anchor><x:CF>Pict</x:CF></x:ClientData></v:shape>'
                   for n, (shape, row, rows, columns) in enumerate(shapes, 1))
    return ('<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel">'
            '<v:shapetype id="_x0000_t75" coordsize="21600,21600" o:spt="75" path="m@4@5l@4@11@9@11@9@5xe" filled="f" stroked="f"/>' + body + "</xml>")


def rels(*targets):
    return HEAD + f'<Relationships xmlns="{P}">' + "".join(f'<Relationship Id="rId{n}" Type="{R}/{kind}" Target="{to}"/>' for n, (kind, to) in enumerate(targets, 1)) + "</Relationships>"


def part(name, kind):
    return f'<Override PartName="{name}" ContentType="{CT}.{kind}+xml"/>'


files = {
    "[Content_Types].xml": HEAD + '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
    '<Default Extension="xml" ContentType="application/xml"/><Default Extension="wmf" ContentType="image/x-wmf"/><Default Extension="emf" ContentType="image/x-emf"/>'
    f'<Default Extension="vml" ContentType="{CT}.vmlDrawing"/><Default Extension="bin" ContentType="{CT}.oleObject"/>'
    + part("/xl/workbook.xml", "spreadsheetml.sheet.main") + part("/xl/worksheets/sheet1.xml", "spreadsheetml.worksheet") + part("/xl/worksheets/sheet2.xml", "spreadsheetml.worksheet") + "</Types>",
    "_rels/.rels": rels(("officeDocument", "xl/workbook.xml")),
    "xl/workbook.xml": HEAD + f'<workbook xmlns="{S}" xmlns:r="{R}"><sheets><sheet name="Old" sheetId="1" r:id="rId1"/><sheet name="Not drawn" sheetId="2" r:id="rId2"/></sheets></workbook>',
    "xl/_rels/workbook.xml.rels": rels(("worksheet", "worksheets/sheet1.xml"), ("worksheet", "worksheets/sheet2.xml")),
    "xl/worksheets/sheet1.xml": sheet([ole(1025, "rId2", "rId3", 1, 4, 3), ole(1026, "rId4", "rId5", 7, 3, 2)]),
    "xl/worksheets/_rels/sheet1.xml.rels": rels(("vmlDrawing", "../drawings/vmlDrawing1.vml"), ("oleObject", "../embeddings/oleObject1.bin"), ("image", "../media/image1.wmf"),
                                                ("oleObject", "../embeddings/oleObject2.bin"), ("image", "../media/image2.emf")),
    "xl/worksheets/sheet2.xml": sheet([ole(2049, "rId2", "rId3", 1, 3, 2)]),
    "xl/worksheets/_rels/sheet2.xml.rels": rels(("vmlDrawing", "../drawings/vmlDrawing2.vml"), ("oleObject", "../embeddings/oleObject3.bin"), ("image", "../media/image3.emf")),
    "xl/drawings/vmlDrawing1.vml": vml((1025, 1, 4, 3), (1026, 7, 3, 2)),
    "xl/drawings/_rels/vmlDrawing1.vml.rels": rels(("image", "../media/image1.wmf"), ("image", "../media/image2.emf")),
    "xl/drawings/vmlDrawing2.vml": vml((2049, 1, 3, 2)),
    "xl/drawings/_rels/vmlDrawing2.vml.rels": rels(("image", "../media/image3.emf")),
    "xl/embeddings/oleObject1.bin": b"none", "xl/embeddings/oleObject2.bin": b"none", "xl/embeddings/oleObject3.bin": b"none",
    "xl/media/image1.wmf": mean, "xl/media/image2.emf": root, "xl/media/image3.emf": flooded,
}
with zipfile.ZipFile(sys.argv[1], "w", zipfile.ZIP_DEFLATED) as z:
    for name, data in files.items():
        z.writestr(zipfile.ZipInfo(name), data)
