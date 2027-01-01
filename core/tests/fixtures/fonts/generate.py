import sys, random, zlib
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.pens.t2CharStringPen import T2CharStringPen
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables import ttProgram
from fontTools.ttLib.woff2 import WOFF2FlavorData
from fontTools.ttLib.sfnt import WOFFFlavorData
from fontTools.designspaceLib import DesignSpaceDocument, AxisDescriptor, SourceDescriptor
from fontTools import varLib

OUT = sys.argv[1]
LICENSE = "Synthetic test font created for Iqleb fixtures; released under CC0 1.0."

def draw(pen, rng, kind, scale=1):
    if kind == "square":
        pen.moveTo((100, 0)); pen.lineTo((100, 700 * scale)); pen.lineTo((600, 700 * scale)); pen.lineTo((600, 0)); pen.closePath()
    elif kind == "curve":
        pen.moveTo((0, 0)); pen.qCurveTo((250, 900), (500, 0)); pen.closePath()
        pen.moveTo((100, 100)); pen.lineTo((250, 400)); pen.lineTo((400, 100)); pen.closePath()
    elif kind == "far":
        pen.moveTo((-300, -200)); pen.lineTo((-300, 1900 * scale)); pen.lineTo((3000 * scale, 1900 * scale)); pen.lineTo((3000 * scale, -200)); pen.closePath()
    elif kind == "dense":
        pts = [(rng.randint(-50, 950), rng.randint(-200, 900)) for _ in range(300)]
        pen.moveTo(pts[0])
        for p in pts[1:]: pen.lineTo(p)
        pen.closePath()

def ttf_glyph(rng, kind, hinted=False, scale=1):
    pen = TTGlyphPen(None); draw(pen, rng, kind, scale); g = pen.glyph()
    if hinted:
        prog = ttProgram.Program(); prog.fromBytecode(bytes([0xB0, 0x01, 0x2B, 0x59]))
        g.program = prog
    return g

def build_ttf(path, cmap, families, seed, upm=1000, composite=True, tail_mono=False, flavor=None, meta=False, version=1.5, padding=4):
    rng = random.Random(seed)
    names = [".notdef", "space"] + [f"g{i}" for i in range(len(cmap))]
    fb = FontBuilder(upm, isTTF=True)
    fb.setupGlyphOrder(names)
    fb.setupCharacterMap({0x20: "space", **{cp: f"g{i}" for i, cp in enumerate(cmap)}})
    kinds = ["square", "curve", "far", "dense"]
    glyphs = {".notdef": ttf_glyph(rng, "square", True), "space": TTGlyphPen(None).glyph()}
    for i, cp in enumerate(cmap):
        glyphs[f"g{i}"] = ttf_glyph(rng, ("dense" if i % 25 == 3 else kinds[i % 3]) if i % 7 else "square", hinted=(i % 3 == 0), scale=1)
    if composite and len(cmap) > 2:
        pen = TTGlyphPen(glyphs)
        pen.addComponent("g0", (1, 0, 0, 1, 0, 0)); pen.addComponent("g1", (0.5, 0, 0, 0.5, 120, 600))
        glyphs["g2"] = pen.glyph()
    fb.setupGlyf(glyphs)
    fb.font['glyf'].padding = padding
    metrics = {n: (500 + (zlib.crc32(n.encode()) % 300) if not tail_mono else 600, 0) for n in names}
    fb.setupHorizontalMetrics({n: (w, getattr(glyphs[n], "xMin", 0) if hasattr(glyphs[n], "xMin") else 0) for n, (w, _) in metrics.items()})
    fb.setupHorizontalHeader(ascent=800, descent=-200)
    fb.setupNameTable({"familyName": families[0], "styleName": families[1], "uniqueFontIdentifier": families[0] + "-" + families[1], "fullName": families[0] + " " + families[1], "psName": families[0] + "-" + families[1], "version": "Version 1.0", "licenseDescription": LICENSE})
    fb.setupOS2(sTypoAscender=800, sTypoDescender=-200, usWinAscent=900, usWinDescent=250)
    fb.setupPost()
    fb.font["head"].fontRevision = version
    fb.setupDummyDSIG() if False else None
    font = fb.font
    prog = ttProgram.Program(); prog.fromBytecode(bytes([0xB8, 0x00, 0x20, 0x2C]))
    font["fpgm"] = newTable("fpgm"); font["fpgm"].program = prog
    font["prep"] = newTable("prep"); font["prep"].program = ttProgram.Program(); font["prep"].program.fromBytecode(bytes([0xB0, 0x01]))
    font["cvt "] = newTable("cvt "); import array; font["cvt "].values = array.array("h", [10, 20, -30, 400])
    font["gasp"] = newTable("gasp"); font["gasp"].version = 1; font["gasp"].gaspRange = {0xFFFF: 15}
    return font

def save(font, name, flavor=None, flavor_data=None):
    font.flavor = flavor
    if flavor_data is not None: font.flavorData = flavor_data
    font.save(f"{OUT}/{name}")

latin = build_ttf(None, [0x41, 0x42, 0x45, 0xE9, 0xE8, 0x61, 0x62, 0x63], ("Iqleb Latin Test", "Regular"), 1)
save(latin, "latin.ttf")
save(build_ttf(None, [0x41, 0x42, 0x45, 0xE9, 0xE8, 0x61, 0x62, 0x63], ("Iqleb Latin Test", "Regular"), 1, padding=1), "latin-unpadded.ttf")
arabic = build_ttf(None, list(range(0x627, 0x648)), ("Iqleb Arabic Test", "Regular"), 2)
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
addOpenTypeFeaturesFromString(arabic, "languagesystem DFLT dflt; languagesystem arab dflt; feature init { sub g0 by g1; } init; feature medi { sub g1 by g2; } medi;")
save(arabic, "arabic.ttf")
cjk = build_ttf(None, list(range(0x4E00, 0x4E00 + 330)), ("Iqleb CJK Test", "Regular"), 3, tail_mono=True)
save(cjk, "cjk.ttf")
meta_xml = b'<?xml version="1.0" encoding="UTF-8"?><metadata version="1.0"><uniqueid id="com.iqleb.test.latin"/><vendor name="Iqleb" url="https://example.invalid/"/><credits><credit name="Iqleb fixtures" role="Designer"/></credits><license url="https://creativecommons.org/publicdomain/zero/1.0/"><text lang="en">CC0 1.0</text></license></metadata>'
fd = WOFFFlavorData(); fd.majorVersion = 1; fd.minorVersion = 5; fd.metaData = meta_xml; fd.privData = b"IQLEB-PRIVATE-DATA\x00\x01\x02"
save(TTFont(f"{OUT}/latin.ttf"), "metadata.woff", "woff", fd)
fd2 = WOFF2FlavorData(); fd2.majorVersion = 1; fd2.minorVersion = 5; fd2.metaData = meta_xml; fd2.privData = b"IQLEB-PRIVATE-DATA\x00\x01\x02"
save(TTFont(f"{OUT}/latin.ttf"), "metadata.woff2", "woff2", fd2)
for n in ("latin", "arabic", "cjk"):
    save(TTFont(f"{OUT}/{n}.ttf"), f"{n}.fonttools.woff2", "woff2")
    save(TTFont(f"{OUT}/{n}.ttf"), f"{n}.fonttools.woff", "woff")

fb = FontBuilder(1000, isTTF=False)
names = [".notdef", "A", "B", "C"]
fb.setupGlyphOrder(names); fb.setupCharacterMap({0x41: "A", 0x42: "B", 0x43: "C"})
cs = {}
for n in names:
    pen = T2CharStringPen(600, None); draw(pen, random.Random(4), "square" if n != "B" else "far"); cs[n] = pen.getCharString()
fb.setupCFF("IqlebCff-Regular", {"FullName": "Iqleb CFF Test Regular"}, cs, {})
fb.setupHorizontalMetrics({n: (600, 100) for n in names}); fb.setupHorizontalHeader(ascent=800, descent=-200)
fb.setupNameTable({"familyName": "Iqleb CFF Test", "styleName": "Regular", "licenseDescription": LICENSE})
fb.setupOS2(sTypoAscender=800, sTypoDescender=-200, usWinAscent=900, usWinDescent=250); fb.setupPost()
fb.font.save(f"{OUT}/cff.otf")
save(TTFont(f"{OUT}/cff.otf"), "cff.fonttools.woff2", "woff2")

masters = []
for wght, w in ((400, 500), (700, 640)):
    f = build_ttf(None, [0x41, 0x42, 0x43], ("Iqleb Variable Test", "Regular"), 5, composite=False)
    for gn in f["glyf"].glyphs:
        g = f["glyf"][gn]
        if hasattr(g, "coordinates") and g.numberOfContours > 0:
            g.coordinates.scale((w / 500, 1))
    path = f"{OUT}/master-{wght}.ttf"; f.save(path); masters.append((wght, path))
ds = DesignSpaceDocument()
ax = AxisDescriptor(); ax.name = "Weight"; ax.tag = "wght"; ax.minimum = 400; ax.default = 400; ax.maximum = 700; ds.addAxis(ax)
for wght, path in masters:
    s = SourceDescriptor(); s.path = path; s.location = {"Weight": wght}; s.name = f"m{wght}"; ds.addSource(s)
vf, _, _ = varLib.build(ds)
vf.save(f"{OUT}/variable.ttf")
for _, path in masters:
    import os; os.remove(path)
save(TTFont(f"{OUT}/variable.ttf"), "variable.fonttools.woff2", "woff2")
print("ok")
