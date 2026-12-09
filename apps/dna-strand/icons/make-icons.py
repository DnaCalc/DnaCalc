"""Renders DNA Calc's application icons from the SVG masters beside this script (dc-9oe02).

    python apps/dna-strand/icons/make-icons.py           write every output below
    python apps/dna-strand/icons/make-icons.py --check   render in memory and compare with the files
    python apps/dna-strand/icons/make-icons.py --exe FILE.exe --ico FILE.ico
                                                         check that FILE.exe's application icon
                                                         (the first icon group) is FILE.ico

Masters, one set per application: <app>.svg (viewBox 256, every edge on a 16-unit grid, so 16, 32,
48, 64, 96, 128, 192, 256 and 512 px land on whole pixels) and the hand-hinted <app>-20.svg and
<app>-24.svg (whole-pixel forms for 20 and 24 px; 40 px is the 20 px form doubled). Any other size
is the master with its edges rounded to whole pixels. The masters use a small SVG subset (rect
elements with x, y, width, height, rx and a #RRGGBB fill, drawn in order), which this script draws
directly; every fill must be a colour of apps/dna-strand/src/palette.rs.

Outputs:
- the Windows icons both executables embed (apps/*-desktop/version.rc), which the MSIs also use
  for the product and Add/Remove Programs icon: 16, 20, 24, 32, 40 and 48 px as 32-bit BMP
  entries with their mask, 64, 96, 128 and 256 px as PNG entries;
- per web application, under web/icons: favicon.ico (16, 32, 48, PNG entries), apple-touch-icon.png (180),
  icon-192.png and icon-512.png, and manifest.json naming them and the SVG master.
Needs Pillow. Rendering is deterministic: running it twice writes the same bytes."""
import io
import json
import math
import os
import re
import struct
import sys
import xml.etree.ElementTree as ET

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
PALETTE = os.path.join(ROOT, "apps", "dna-strand", "src", "palette.rs")
SVG = "{http://www.w3.org/2000/svg}"

# The sizes Windows asks an application icon for (100 % to 300 % scaling, list and tile views).
ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
# Entries at or above this size are stored as PNG, smaller ones as BMP.
PNG_FROM = 64
FAVICON_SIZES = [16, 32, 48]

APPS = [
    {
        "master": "dna-calc",
        "name": "DNA Calc",
        "short_name": "DNA Calc",
        "ico": "apps/dna-calc-desktop/icon/calc.ico",
        "web": "apps/dna-calc/web/icons",
        "theme": "#193F49",
        "background": "#EDF1F2",
    },
    {
        "master": "formula-explorer",
        "name": "DNA Calc - Formula Explorer",
        "short_name": "Formula Explorer",
        "ico": "apps/dna-onecalc-desktop/icon/onecalc.ico",
        "web": "apps/dna-onecalc/web/icons",
        "theme": "#193F49",
        "background": "#EDF1F2",
    },
]


def palette():
    """The #RRGGBB colours palette.rs defines."""
    with open(PALETTE, encoding="utf-8") as f:
        text = f.read()
    colours = set(re.findall(r'_HEX: &str = "#([0-9A-Fa-f]{6})";', text))
    if not colours:
        raise SystemExit(f"no colours found in {PALETTE}")
    return {c.upper() for c in colours}


def parse(path, allowed):
    """(units, rects) of a master: rects are (x, y, w, h, rx, (r, g, b)) in drawing order."""
    root = ET.parse(path).getroot()
    box = [float(v) for v in root.get("viewBox", "").split()]
    if len(box) != 4 or box[0] or box[1] or box[2] != box[3]:
        raise SystemExit(f"{path}: the viewBox must be 0 0 N N")
    rects = []
    for element in root.iter():
        tag = element.tag.replace(SVG, "")
        if tag in ("svg", "title"):
            continue
        if tag != "rect":
            raise SystemExit(f"{path}: <{tag}> is outside the subset this script draws (rect only)")
        fill = element.get("fill", "")
        if not re.fullmatch(r"#[0-9A-Fa-f]{6}", fill):
            raise SystemExit(f"{path}: fill {fill!r} is not #RRGGBB")
        if fill[1:].upper() not in allowed:
            raise SystemExit(f"{path}: fill {fill} is not a palette.rs colour")
        rgb = tuple(int(fill[i : i + 2], 16) for i in (1, 3, 5))
        values = [float(element.get(k, "0")) for k in ("x", "y", "width", "height", "rx")]
        rects.append((*values, rgb))
    return box[2], rects


def masters(name, allowed):
    """{units: rects} of an application's masters: 256 and its hinted forms."""
    found = {}
    for file in sorted(os.listdir(HERE)):
        match = re.fullmatch(re.escape(name) + r"(?:-(\d+))?\.svg", file)
        if match:
            units, rects = parse(os.path.join(HERE, file), allowed)
            if match.group(1) and int(match.group(1)) != units:
                raise SystemExit(f"{file}: its viewBox is {units:g}, not {match.group(1)}")
            found[int(units)] = rects
    if 256 not in found:
        raise SystemExit(f"{name}.svg (viewBox 0 0 256 256) is missing")
    return found


def pick(found, size):
    """The master a size is drawn from: the 256 master where its 16-unit grid lands on whole
    pixels or the size is large, else a hinted form the size is a whole multiple of."""
    if size % 16 == 0 or size >= 64:
        return found[256]
    for units in sorted(found):
        if units < 256 and size % units == 0:
            return found[units]
    return found[256]


def whole(v):
    return math.floor(v + 0.5)


def render(rects, units, size):
    """The rects drawn at size px: edges rounded to whole pixels, corners anti-aliased by drawing
    at a multiple of the size and averaging (premultiplied, so transparent edges keep their colour)."""
    scale = size / units
    factor = max(4, 1024 // size)
    big = Image.new("RGBA", (size * factor, size * factor), (0, 0, 0, 0))
    draw = ImageDraw.Draw(big)
    for x, y, w, h, rx, rgb in rects:
        x0, y0 = whole(x * scale), whole(y * scale)
        x1, y1 = max(whole((x + w) * scale), x0 + 1), max(whole((y + h) * scale), y0 + 1)
        radius = min(rx * scale, (x1 - x0) / 2, (y1 - y0) / 2) * factor
        box = (x0 * factor, y0 * factor, x1 * factor - 1, y1 * factor - 1)
        draw.rounded_rectangle(box, radius=radius, fill=rgb + (255,))
    return big.convert("RGBa").reduce(factor).convert("RGBA")


def draw(found, size):
    rects = pick(found, size)
    units = next(u for u, r in found.items() if r is rects)
    return render(rects, units, size)


def png_bytes(image):
    out = io.BytesIO()
    image.save(out, format="PNG", optimize=True)
    return out.getvalue()


def bmp_entry(image):
    """An icon directory's BMP entry: BITMAPINFOHEADER (height doubled), 32-bit BGRA rows bottom
    up, then the 1-bit AND mask (set where fully transparent), rows padded to 32 bits."""
    size = image.width
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    pixels = image.load()
    colour = bytearray()
    mask = bytearray()
    stride = ((size + 31) // 32) * 4
    for y in range(size - 1, -1, -1):
        row_mask = bytearray(stride)
        for x in range(size):
            r, g, b, a = pixels[x, y]
            colour += bytes((b, g, r, a))
            if a == 0:
                row_mask[x // 8] |= 0x80 >> (x % 8)
        mask += row_mask
    return header + bytes(colour) + bytes(mask)


def ico_bytes(images, png_from=PNG_FROM):
    """A .ico of the images (square, ascending), BMP below png_from px and PNG from it."""
    entries = []
    for image in images:
        data = png_bytes(image) if image.width >= png_from else bmp_entry(image)
        entries.append((image.width, data))
    out = bytearray(struct.pack("<HHH", 0, 1, len(entries)))
    offset = 6 + 16 * len(entries)
    for size, data in entries:
        side = 0 if size >= 256 else size
        out += struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    for _, data in entries:
        out += data
    return bytes(out)


def read_ico(data):
    """{size: RGBA image} of a .ico's entries, decoding BMP and PNG entries."""
    reserved, kind, count = struct.unpack_from("<HHH", data, 0)
    if reserved != 0 or kind != 1:
        raise ValueError("not an icon directory")
    images = {}
    for i in range(count):
        w, h, _, _, _, bits, length, offset = struct.unpack_from("<BBBBHHII", data, 6 + 16 * i)
        images[w or 256] = decode_entry(data[offset : offset + length])
    return images


def decode_entry(blob):
    if blob[:8] == b"\x89PNG\r\n\x1a\n":
        return Image.open(io.BytesIO(blob)).convert("RGBA")
    _, width, height2, _, bits = struct.unpack_from("<IiiHH", blob, 0)
    if bits != 32:
        raise ValueError(f"{bits}-bit BMP entry; this script writes and reads 32-bit entries")
    size = width
    image = Image.new("RGBA", (size, size))
    pixels = image.load()
    position = 40
    for y in range(size - 1, -1, -1):
        for x in range(size):
            b, g, r, a = blob[position : position + 4]
            pixels[x, y] = (r, g, b, a)
            position += 4
    return image


def outputs(allowed):
    """{repository path: bytes} of every output."""
    files = {}
    for app in APPS:
        found = masters(app["master"], allowed)
        files[app["ico"]] = ico_bytes([draw(found, s) for s in ICO_SIZES])
        web = app["web"]
        files[f"{web}/favicon.ico"] = ico_bytes([draw(found, s) for s in FAVICON_SIZES], png_from=0)
        for name, size in (("apple-touch-icon.png", 180), ("icon-192.png", 192), ("icon-512.png", 512)):
            files[f"{web}/{name}"] = png_bytes(draw(found, size))
        manifest = {
            "name": app["name"],
            "short_name": app["short_name"],
            "display": "browser",
            "theme_color": app["theme"],
            "background_color": app["background"],
            "icons": [
                {"src": "icon-192.png", "sizes": "192x192", "type": "image/png"},
                {"src": "icon-512.png", "sizes": "512x512", "type": "image/png"},
                {"src": f"{app['master']}.svg", "sizes": "any", "type": "image/svg+xml"},
            ],
        }
        files[f"{web}/manifest.json"] = (json.dumps(manifest, indent=2) + "\n").encode()
    return files


def pixels_equal(a, b):
    return a.size == b.size and a.tobytes() == b.tobytes()


def check(files):
    """Compares the files with a fresh render: icon entries and PNGs by their pixels (PNG and
    zlib encoders may differ between machines), everything else by its bytes."""
    failures = []
    for path, want in files.items():
        full = os.path.join(ROOT, path)
        if not os.path.isfile(full):
            failures.append(f"{path}: missing")
            continue
        with open(full, "rb") as f:
            have = f.read()
        if path.endswith(".ico"):
            got, expected = read_ico(have), read_ico(want)
            if sorted(got) != sorted(expected):
                failures.append(f"{path}: sizes {sorted(got)}, want {sorted(expected)}")
                continue
            for size in expected:
                if not pixels_equal(got[size], expected[size]):
                    failures.append(f"{path}: the {size} px entry differs from the masters")
        elif path.endswith(".png"):
            if not pixels_equal(Image.open(full).convert("RGBA"), Image.open(io.BytesIO(want)).convert("RGBA")):
                failures.append(f"{path}: differs from the masters")
        elif have.replace(b"\r\n", b"\n") != want:
            failures.append(f"{path}: differs from what this script writes")
    for app in APPS:
        rc = os.path.join(ROOT, os.path.dirname(os.path.dirname(app["ico"])), "version.rc")
        with open(rc, encoding="utf-8") as f:
            if f'1 ICON "icon/{os.path.basename(app["ico"])}"' not in f.read():
                failures.append(f"{rc}: does not embed icon/{os.path.basename(app['ico'])} as icon 1")
    return failures


def resources(data):
    """{(type, id): [(language, bytes)]} of a PE file's resource directory (two levels deep)."""
    if data[:2] != b"MZ":
        raise ValueError("not a PE file")
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe : pe + 4] != b"PE\0\0":
        raise ValueError("no PE signature")
    sections = struct.unpack_from("<H", data, pe + 6)[0]
    optional = struct.unpack_from("<H", data, pe + 20)[0]
    magic = struct.unpack_from("<H", data, pe + 24)[0]
    directories = pe + 24 + (112 if magic == 0x20B else 96)
    rva, _ = struct.unpack_from("<II", data, directories + 2 * 8)
    table = pe + 24 + optional
    base = None
    for i in range(sections):
        _, vsize, vaddr, rawsize, rawptr = struct.unpack_from("<8sIIII", data, table + 40 * i)
        if vaddr <= rva < vaddr + max(vsize, rawsize):
            base = (vaddr, rawptr)
    if base is None:
        raise ValueError("no resource section")
    vaddr, rawptr = base
    root = rawptr + (rva - vaddr)

    def entries(offset):
        named, numbered = struct.unpack_from("<HH", data, offset + 12)
        for i in range(named + numbered):
            ident, target = struct.unpack_from("<II", data, offset + 16 + 8 * i)
            yield ident, target

    found = {}
    for kind, sub in entries(root):
        for ident, langs in entries(root + (sub & 0x7FFFFFFF)):
            for lang, leaf in entries(root + (langs & 0x7FFFFFFF)):
                data_rva, size = struct.unpack_from("<II", data, root + leaf)
                start = rawptr + (data_rva - vaddr)
                found.setdefault((kind, ident), []).append((lang, data[start : start + size]))
    return found


def exe_icon(path):
    """{size: RGBA image} of the first icon group (RT_GROUP_ICON) in an executable."""
    with open(path, "rb") as f:
        found = resources(f.read())
    groups = sorted(k for k in found if k[0] == 14)
    if not groups:
        raise ValueError(f"{path}: no icon group")
    group = found[groups[0]][0][1]
    _, _, count = struct.unpack_from("<HHH", group, 0)
    images = {}
    for i in range(count):
        w, _, _, _, _, _, _, ident = struct.unpack_from("<BBBBHHIH", group, 6 + 14 * i)
        images[w or 256] = decode_entry(found[(3, ident)][0][1])
    return images


def check_exe(exe, ico):
    with open(ico, "rb") as f:
        want = read_ico(f.read())
    got = exe_icon(exe)
    failures = []
    if sorted(got) != sorted(want):
        failures.append(f"{exe}: icon sizes {sorted(got)}, want {sorted(want)} ({ico})")
    for size in want:
        if size in got and not pixels_equal(got[size], want[size]):
            failures.append(f"{exe}: the {size} px icon differs from {ico}")
    return failures


def main(argv):
    if "--exe" in argv:
        exe, ico = argv[argv.index("--exe") + 1], argv[argv.index("--ico") + 1]
        failures = check_exe(exe, ico)
        for line in failures:
            print(line)
        print(f"{exe}: {'icon differs' if failures else 'embeds ' + ico}")
        return 1 if failures else 0
    files = outputs(palette())
    if "--check" in argv:
        failures = check(files)
        for line in failures:
            print(line)
        print(f"{len(files)} icon outputs checked, {len(failures)} differ")
        return 1 if failures else 0
    for path, data in files.items():
        full = os.path.join(ROOT, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "wb") as f:
            f.write(data)
        print(f"{path}: {len(data)} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
