"""chart-shapes.xlsx: chart-kinds.xlsx, whose sheet keeps three charts, the first with shapes in it (`c:userShapes`):
a text box and an arrow that go with the chart's size, and a picture of its own size (`cdr:absSizeAnchor`)."""
import os, re, zipfile, zlib, struct

here = os.path.dirname(os.path.abspath(__file__))
C = "http://schemas.openxmlformats.org/drawingml/2006/chart"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"


def png(width, height, colour):
    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))
    rows = (b"\0" + bytes(colour) * width) * height
    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


def corner(name, x, y):
    return f"<cdr:{name}><cdr:x>{x}</cdr:x><cdr:y>{y}</cdr:y></cdr:{name}>"


CDR = 'xmlns:cdr="http://schemas.openxmlformats.org/drawingml/2006/chartDrawing"'
shapes = (
    '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
    f'<c:userShapes xmlns:c="{C}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">'
    f'<cdr:relSizeAnchor {CDR}>' + corner("from", "0.1", "0.05") + corner("to", "0.5", "0.2")
    + '<cdr:sp macro="" textlink=""><cdr:nvSpPr><cdr:cNvPr id="2" name="TextBox 1"/><cdr:cNvSpPr txBox="1"/></cdr:nvSpPr>'
    '<cdr:spPr><a:xfrm><a:off x="100000" y="50000"/><a:ext cx="1000000" cy="300000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>'
    '<a:solidFill><a:srgbClr val="FFF2CC"/></a:solidFill></cdr:spPr>'
    '<cdr:txBody><a:bodyPr vertOverflow="clip" wrap="square" rtlCol="0"/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US" sz="1100"/>'
    '<a:t>Target met</a:t></a:r></a:p></cdr:txBody></cdr:sp></cdr:relSizeAnchor>'
    f'<cdr:relSizeAnchor {CDR}>' + corner("from", "0.5", "0.2") + corner("to", "0.7", "0.5")
    + '<cdr:cxnSp macro=""><cdr:nvCxnSpPr><cdr:cNvPr id="3" name="Straight Arrow Connector 2"/><cdr:cNvCxnSpPr/></cdr:nvCxnSpPr>'
    '<cdr:spPr><a:xfrm><a:off x="1200000" y="400000"/><a:ext cx="500000" cy="600000"/></a:xfrm><a:prstGeom prst="straightConnector1"><a:avLst/></a:prstGeom>'
    '<a:ln w="19050"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill><a:tailEnd type="triangle"/></a:ln></cdr:spPr></cdr:cxnSp></cdr:relSizeAnchor>'
    f'<cdr:absSizeAnchor {CDR}>' + corner("from", "0.75", "0.6") + '<cdr:ext cx="381000" cy="190500"/>'
    f'<cdr:pic><cdr:nvPicPr><cdr:cNvPr id="4" name="Picture 3"/><cdr:cNvPicPr/></cdr:nvPicPr><cdr:blipFill><a:blip xmlns:r="{R}" r:embed="rId1"/>'
    '<a:stretch><a:fillRect/></a:stretch></cdr:blipFill><cdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="381000" cy="190500"/></a:xfrm>'
    '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></cdr:spPr></cdr:pic></cdr:absSizeAnchor></c:userShapes>'
)


def related(kind, target):
    return (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        f'<Relationship Id="rId1" Type="{R}/{kind}" Target="{target}"/></Relationships>'
    )


with zipfile.ZipFile(os.path.join(here, "chart-kinds.xlsx")) as kinds:
    parts = {info.filename: kinds.read(info.filename) for info in kinds.infolist()}
keep = {"rId1", "rId2", "rId3"}
drawing = parts["xl/drawings/drawing1.xml"].decode()
anchors = re.findall(r"<xdr:twoCellAnchor.*?</xdr:twoCellAnchor>|<mc:AlternateContent.*?</mc:AlternateContent>", drawing, re.S)
for anchor in anchors:
    if not keep & set(re.findall(r'r:id="(rId\d+)"', anchor)):
        drawing = drawing.replace(anchor, "")
parts["xl/drawings/drawing1.xml"] = drawing.encode()
rels = parts["xl/drawings/_rels/drawing1.xml.rels"].decode()
kept = [one for one in re.findall(r"<Relationship [^>]*/>", rels) if re.search(r'Id="(rId\d+)"', one)[1] in keep]
names = [re.search(r'Target="[^"]*/([^/"]+)"', one)[1] for one in kept]
parts["xl/drawings/_rels/drawing1.xml.rels"] = re.sub(r"(<Relationships[^>]*>).*", lambda m: m[1] + "".join(kept) + "</Relationships>", rels, flags=re.S).encode()
gone = [name for name in parts if name.startswith("xl/charts/") and name.split("/")[-1] not in names]
types = parts["[Content_Types].xml"].decode()
for name in gone:
    del parts[name]
    types = re.sub(rf'<Override PartName="/{re.escape(name)}"[^>]*/>', "", types)
first = f"xl/charts/{names[0]}"
chart = parts[first].decode()
parts[first] = chart.replace("</c:chartSpace>", f'<c:userShapes xmlns:r="{R}" r:id="rId1"/></c:chartSpace>').encode()
parts[f"xl/charts/_rels/{names[0]}.rels"] = related("chartUserShapes", "../drawings/drawing2.xml").encode()
parts["xl/drawings/drawing2.xml"] = shapes.encode()
parts["xl/drawings/_rels/drawing2.xml.rels"] = related("image", "../media/image1.png").encode()
parts["xl/media/image1.png"] = png(4, 2, (0, 176, 80))
if 'Extension="png"' not in types:
    types = types.replace("<Override", '<Default Extension="png" ContentType="image/png"/><Override', 1)
types = types.replace("</Types>", '<Override PartName="/xl/drawings/drawing2.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chartshapes+xml"/></Types>')
parts["[Content_Types].xml"] = types.encode()
with zipfile.ZipFile(os.path.join(here, "chart-shapes.xlsx"), "w", zipfile.ZIP_DEFLATED) as out:
    for name, data in parts.items():
        info = zipfile.ZipInfo(name, (2026, 11, 20, 0, 0, 0))
        info.compress_type = zipfile.ZIP_DEFLATED
        out.writestr(info, data)
