#!/usr/bin/env python3
"""dc-1nbp.22: one-difference variants of a cdoc_m2_1 package, for finding what makes Excel refuse its plain open.

Excel 16.0.20527 refused Workbooks.Open of all three make-fixtures.ps1 packages without CorruptLoad (ww4, 11/11),
while the reader_tolerance controls (make-fixtures.py, also without a styles part) open plainly. Each variant
removes or adds one thing; the first that opens names the defect.

Usage: python -I open-variants.py <package.xlsx> <out-dir>   (standard library only)
"""
import re
import sys
import zipfile
from pathlib import Path

STYLES = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
          '<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'
          '<fonts count="1"><font><sz val="11"/><name val="Aptos Narrow"/><family val="2"/></font></fonts>'
          '<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>'
          '<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>'
          '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>'
          '<cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>'
          '<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>'
          '</styleSheet>')


def read(path):
    with zipfile.ZipFile(path) as z:
        return [(i.filename, z.read(i)) for i in z.infolist()]


def write(parts, path):
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        for name, data in parts:
            info = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, data)


def edit(parts, name, change):
    return [(n, change(d.decode("utf-8")).encode("utf-8") if n == name else d) for n, d in parts]


def no_custom_xml(parts):
    parts = [(n, d) for n, d in parts if not n.startswith("customXml/")]
    parts = edit(parts, "xl/_rels/workbook.xml.rels",
                 lambda t: re.sub(r'<Relationship [^>]*relationships/customXml"[^>]*/>', "", t))
    return edit(parts, "[Content_Types].xml", lambda t: re.sub(r'<Override PartName="/customXml/[^>]*/>', "", t))


def inline_strings(parts):
    sst = dict(parts).get("xl/sharedStrings.xml")
    if sst is None:
        return parts
    texts = re.findall(r"<si><t[^>]*>(.*?)</t></si>", sst.decode("utf-8"))

    def inline(t):
        return re.sub(r'<c r="([A-Z]+[0-9]+)" t="s"><v>(\d+)</v></c>',
                      lambda m: f'<c r="{m.group(1)}" t="inlineStr"><is><t>{texts[int(m.group(2))]}</t></is></c>', t)
    parts = [(n, d) for n, d in parts if n != "xl/sharedStrings.xml"]
    for n, _ in list(parts):
        if n.startswith("xl/worksheets/sheet"):
            parts = edit(parts, n, inline)
    parts = edit(parts, "xl/_rels/workbook.xml.rels",
                 lambda t: re.sub(r'<Relationship [^>]*relationships/sharedStrings"[^>]*/>', "", t))
    return edit(parts, "[Content_Types].xml", lambda t: re.sub(r'<Override PartName="/xl/sharedStrings.xml"[^>]*/>', "", t))


def no_names(parts):
    return edit(parts, "xl/workbook.xml", lambda t: re.sub(r"<definedNames>.*?</definedNames>", "", t))


def no_file_version(parts):
    return edit(parts, "xl/workbook.xml", lambda t: t.replace('<fileVersion appName="xl"/>', ""))


def no_formulas(parts):
    for n, _ in list(parts):
        if n.startswith("xl/worksheets/sheet"):
            parts = edit(parts, n, lambda t: re.sub(r"<f>[^<]*</f>", "", t))
    return parts


def with_styles(parts):
    parts = parts + [("xl/styles.xml", STYLES.encode("utf-8"))]
    parts = edit(parts, "xl/_rels/workbook.xml.rels", lambda t: t.replace(
        "</Relationships>", '<Relationship Id="rIdStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/'
        'relationships/styles" Target="styles.xml"/></Relationships>'))
    return edit(parts, "[Content_Types].xml", lambda t: t.replace(
        "</Types>", '<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.'
        'spreadsheetml.styles+xml"/></Types>'))


VARIANTS = {"as-is": lambda p: p, "no-custom-xml": no_custom_xml, "inline-strings": inline_strings,
            "no-names": no_names, "no-file-version": no_file_version, "no-formulas": no_formulas,
            "with-styles": with_styles}

if __name__ == "__main__":
    source, out = Path(sys.argv[1]), Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    parts = read(source)
    for label, change in VARIANTS.items():
        target = out / f"{source.stem}-{label}.xlsx"
        write(change(parts), target)
        print(target)
