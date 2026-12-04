"""Rebuild model-mdx.xlsx's xl/model/item.data with the model's relationship metadata.

Usage: python3 -I make-model-mdx.py <old model-mdx.xlsx> <original m6-model.xlsx> <new model-mdx.xlsx>

The Linux replay fixture keeps no author or path metadata. Its model part holds three stored files: the
original measure script (copied from the old fixture) and, per table, a dimension file reduced to the table name and,
for Sales, the original `Relationships` element of Sales.6.dim.xml (SHA-256 of the original workbook in README.md).
"""
import re
import sys
import zipfile

old_path, original_path, new_path = sys.argv[1:4]
MODEL = "xl/model/item.data"


def u16(b):
    return b.decode("utf-16-le", errors="replace")


def directory(data):
    s = data.find("<VirtualDirectory>".encode("utf-16-le"))
    e = data.find("</VirtualDirectory>".encode("utf-16-le"), s)
    out = {}
    for ent in u16(data[s:e]).split("<BackupFile>")[1:]:
        g = lambda t: re.search("<%s>(.*?)</%s>" % (t, t), ent).group(1)
        out[g("Path")] = (int(g("Size")), int(g("m_cbOffsetHeader")))
    return out


def lz77(block, plain, out):
    base = len(out)
    at = flags = left = 0
    nib = None
    while len(out) - base < plain:
        if left == 0:
            w = block[at:at + 4]
            if len(w) < 4:
                return
            flags = int.from_bytes(w, "little")
            at += 4
            left = 32
        left -= 1
        bit = (flags >> 31) & 1
        flags = (flags << 1) & 0xFFFFFFFF
        if not bit:
            if at >= len(block):
                return
            out.append(block[at])
            at += 1
        else:
            if at + 2 > len(block):
                return
            m = int.from_bytes(block[at:at + 2], "little")
            at += 2
            off = (m >> 3) + 1
            ln = m & 7
            if ln == 7:
                if nib is None:
                    nib = at
                    ln = block[at] & 15
                    at += 1
                else:
                    ln = block[nib] >> 4
                    nib = None
                if ln == 15:
                    ln = block[at]
                    at += 1
                    if ln == 255:
                        ln = int.from_bytes(block[at:at + 2], "little")
                        at += 2
                        if ln == 0:
                            ln = int.from_bytes(block[at:at + 4], "little")
                            at += 4
                        ln -= 15 + 7
                    ln += 15
                ln += 7
            ln += 3
            for _ in range(ln):
                out.append(out[-off])


def stored_file(data, size, offset):
    f = data[offset:offset + size]
    out = bytearray()
    at = 0
    while at + 4 <= len(f):
        p = int.from_bytes(f[at:at + 2], "little")
        s = int.from_bytes(f[at + 2:at + 4], "little")
        b = f[at + 4:at + 4 + s]
        if len(b) < s:
            break
        at += 4 + s
        if p == s:
            out += b
        else:
            lz77(b, p, out)
    return bytes(out)


def block(payload):
    assert len(payload) < 65536
    n = len(payload)
    return n.to_bytes(2, "little") + n.to_bytes(2, "little") + payload + b"\0\0\0\0"


old = zipfile.ZipFile(old_path).read(MODEL)
old_dir = directory(old)
log = u16(old[old_dir["LOG"][1]:old_dir["LOG"][1] + old_dir["LOG"][0]])
script_storage = re.search(r"MdxScript[^<]*</Path><StoragePath>(.*?)</StoragePath>", log).group(1)
script = stored_file(old, *old_dir[script_storage])

original = zipfile.ZipFile(original_path).read(MODEL)
o_dir = directory(original)
o_log = u16(original[o_dir["LOG"][1]:o_dir["LOG"][1] + o_dir["LOG"][0]])
sales_storage = re.search(r"Sales\.6\.dim\.xml</Path><StoragePath>(.*?)</StoragePath>", o_log).group(1)
sales = stored_file(original, *o_dir[sales_storage]).decode("utf-8")
relationships = re.search(r"<ddl300_300:Relationships>.*?</ddl300_300:Relationships>", sales).group(0)
head = ('<Load xmlns="http://schemas.microsoft.com/analysisservices/2003/engine" '
        'xmlns:ddl300="http://schemas.microsoft.com/analysisservices/2011/engine/300" '
        'xmlns:ddl300_300="http://schemas.microsoft.com/analysisservices/2011/engine/300/300">'
        "<ObjectDefinition><Dimension><Name>%s</Name><ID>%s</ID>")
tail = "</Dimension></ObjectDefinition></Load>"
files = {
    "sales": (head % ("Sales", "Sales") + "<Hierarchies/>" + relationships + tail).encode("utf-8"),
    "regions": (head % ("Regions", "Regions") + tail).encode("utf-8"),
    "script": script,
}
log_text = (
    "<Log>"
    "<BackupFile><Path>Sales.6.dim.xml</Path><StoragePath>sales</StoragePath></BackupFile>"
    "<BackupFile><Path>Regions.6.dim.xml</Path><StoragePath>regions</StoragePath></BackupFile>"
    "<BackupFile><Path>MdxScript.5.scr.xml</Path><StoragePath>script</StoragePath></BackupFile>"
    "</Log>"
).encode("utf-16-le")
body = bytearray()
entries = []
parts = [("LOG", log_text)] + [(name, block(content)) for name, content in files.items()]
for name, content in parts:
    entries.append((name, len(content), len(body)))
    body += content
dir_text = "<VirtualDirectory>" + "".join(
    "<BackupFile><Path>%s</Path><Size>%d</Size><m_cbOffsetHeader>%d</m_cbOffsetHeader></BackupFile>" % e
    for e in entries
) + "</VirtualDirectory>"
item = bytes(body) + dir_text.encode("utf-16-le")

with zipfile.ZipFile(old_path) as src, zipfile.ZipFile(new_path, "w", zipfile.ZIP_DEFLATED) as dst:
    for info in src.infolist():
        data = item if info.filename == MODEL else src.read(info.filename)
        dst.writestr(info, data)
