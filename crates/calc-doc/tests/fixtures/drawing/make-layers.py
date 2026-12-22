#!/usr/bin/env python3
"""Writes layers.xlsx (own work, dc-a5pyx) from chart-kinds.xlsx: its first two charts between two shapes.
From the bottom to the top the drawing holds a filled Panel behind both charts, the charts, and a Badge
over the second chart's upper right corner.
Run: python3 -I make-layers.py chart-kinds.xlsx layers.xlsx"""
import re, sys, zipfile

source, target = zipfile.ZipFile(sys.argv[1]), sys.argv[2]
DRAWING = "xl/drawings/drawing1.xml"

def corners(left, top, right, bottom):
    point = lambda tag, col, row: (f"<xdr:{tag}><xdr:col>{col}</xdr:col><xdr:colOff>0</xdr:colOff>"
                                   f"<xdr:row>{row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:{tag}>")
    return point("from", left, top) + point("to", right, bottom)

def shape(number, name, fill, at):
    return (f'<xdr:twoCellAnchor>{corners(*at)}<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{number}" name="{name}"/>'
            '<xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></a:xfrm>'
            '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>'
            f'<a:solidFill><a:srgbClr val="{fill}"/></a:solidFill><a:ln><a:noFill/></a:ln></xdr:spPr></xdr:sp>'
            '<xdr:clientData/></xdr:twoCellAnchor>')

text = source.read(DRAWING).decode()
head = text[:text.index("<xdr:twoCellAnchor>")]
charts = re.findall(r"<xdr:twoCellAnchor>.*?</xdr:twoCellAnchor>", text, re.S)[:2]
place = lambda chart, at: re.sub(r"<xdr:from>.*?</xdr:to>", corners(*at), chart, flags=re.S)
drawing = (head + shape(40, "Panel", "D9E1F2", (4, 1, 15, 16)) + place(charts[0], (5, 2, 9, 15))
           + place(charts[1], (10, 2, 14, 15)) + shape(41, "Badge", "C00000", (12, 1, 15, 5)) + "</xdr:wsDr>")

kept = lambda name: "charts/" not in name or re.search(r"charts/(?:_rels/)?chart[12]\.xml", name) is not None
with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as out:
    for info in source.infolist():
        if not kept(info.filename):
            continue
        body = source.read(info.filename)
        if info.filename == DRAWING:
            body = drawing.encode()
        elif info.filename in ("[Content_Types].xml", "xl/drawings/_rels/drawing1.xml.rels"):
            body = re.sub(r"<(?:Override|Relationship) [^>]*/>", lambda m: m[0] if kept(m[0]) else "", body.decode()).encode()
        out.writestr(zipfile.ZipInfo(info.filename, (2026, 12, 22, 0, 0, 0)), body, zipfile.ZIP_DEFLATED)
