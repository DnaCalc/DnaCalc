"""Writes the encrypted workbooks beside this file, each A1 = 42.5 and B1 = classified, password "pässwörd"
(velvet.xlsx: the password Excel tries itself). They are encrypted by msoffcrypto-tool (MIT) and, for the
standard encryption of Excel 2007, by the lines below, so neither is made by the code under test.

    pip install msoffcrypto-tool && python make.py
"""

import hashlib, io, os, struct, zipfile
from pathlib import Path

from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
from msoffcrypto.format.ooxml import OOXMLFile
from msoffcrypto.method.container.ecma376_encrypted import ECMA376Encrypted

HERE = Path(__file__).parent
PASSWORD = "pässwörd"
SML = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PKG = "http://schemas.openxmlformats.org/package/2006"
CT = "application/vnd.openxmlformats-officedocument.spreadsheetml"


def workbook():
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        def put(name, xml):
            z.writestr(zipfile.ZipInfo(name), '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' + xml)
        put("[Content_Types].xml", f'<Types xmlns="{PKG}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="{CT}.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{CT}.worksheet+xml"/></Types>')
        put("_rels/.rels", f'<Relationships xmlns="{PKG}/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>')
        put("xl/workbook.xml", f'<workbook xmlns="{SML}" xmlns:r="{REL}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>')
        put("xl/_rels/workbook.xml.rels", f'<Relationships xmlns="{PKG}/relationships"><Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>')
        put("xl/worksheets/sheet1.xml", f'<worksheet xmlns="{SML}"><sheetData><row r="1"><c r="A1"><v>42.5</v></c><c r="B1" t="inlineStr"><is><t>classified</t></is></c></row></sheetData></worksheet>')
        # Bytes that don't compress, so that the package has more than one encrypted segment.
        z.writestr(zipfile.ZipInfo("filler.bin"), b"".join(hashlib.sha256(bytes([i])).digest() for i in range(200)))
    return out.getvalue()


def agile(package, password, name):
    out = io.BytesIO()
    OOXMLFile(io.BytesIO(package)).encrypt(password, out)
    (HERE / name).write_bytes(out.getvalue())


def standard(package, password, bits, name):
    sha1 = lambda *parts: hashlib.sha1(b"".join(parts)).digest()
    salt, verifier = os.urandom(16), os.urandom(16)
    hashed = sha1(salt, password.encode("utf-16-le"))
    for i in range(50000):
        hashed = sha1(struct.pack("<I", i), hashed)
    hashed = sha1(hashed, struct.pack("<I", 0))
    half = lambda fill: sha1(bytes(b ^ fill for b in hashed.ljust(64, b"\0")))
    key = (half(0x36) + half(0x5C))[: bits // 8]
    seal = lambda data: Cipher(algorithms.AES(key), modes.ECB()).encryptor().update(data.ljust((len(data) + 15) // 16 * 16, b"\0"))
    provider = "Microsoft Enhanced RSA and AES Cryptographic Provider\0".encode("utf-16-le")
    header = struct.pack("<8I", 0x24, 0, {128: 0x660E, 192: 0x660F, 256: 0x6610}[bits], 0x8004, bits, 0x18, 0, 0) + provider
    info = struct.pack("<HHII", 3, 2, 0x24, len(header)) + header
    info += struct.pack("<I", 16) + salt + seal(verifier) + struct.pack("<I", 20) + seal(sha1(verifier))
    out = io.BytesIO()
    ECMA376Encrypted(struct.pack("<Q", len(package)) + seal(package), info).write_to(out)
    (HERE / name).write_bytes(out.getvalue())


package = workbook()
agile(package, PASSWORD, "agile.xlsx")
agile(package, "VelvetSweatshop", "velvet.xlsx")
standard(package, PASSWORD, 128, "standard-128.xlsx")
standard(package, PASSWORD, 256, "standard-256.xlsx")
