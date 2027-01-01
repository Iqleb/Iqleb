import struct, sys
from fontTools.ttLib import TTFont, TTCollection

OUT = sys.argv[1]
XOR = 0x50
TTEMBED_TTCOMPRESSED = 0x4
TTEMBED_XORENCRYPTDATA = 0x10000000

def renamed(path, style, weight):
    font = TTFont(path)
    for record in font["name"].names:
        if record.nameID in (2, 4, 6, 17):
            text = record.toUnicode()
            if record.nameID == 2 or record.nameID == 17:
                record.string = style
            elif record.nameID == 4:
                record.string = text.rsplit(" ", 1)[0] + " " + style
            else:
                record.string = text.rsplit("-", 1)[0] + "-" + style
    font["OS/2"].usWeightClass = weight
    return font

def name(font, name_id):
    return font["name"].getDebugName(name_id) or ""

def utf16(text):
    return text.encode("utf-16-le")

def eot(path, flags=0, version=0x00020001, payload=None, root=b"", eudc=None, signature=b""):
    raw = open(path, "rb").read() if payload is None else payload
    font = TTFont(path)
    os2, head = font["OS/2"], font["head"]
    data = bytes(byte ^ XOR for byte in raw) if flags & TTEMBED_XORENCRYPTDATA else raw
    panose = os2.panose
    body = bytes([panose.bFamilyType, panose.bSerifStyle, panose.bWeight, panose.bProportion, panose.bContrast, panose.bStrokeVariation, panose.bArmStyle, panose.bLetterForm, panose.bMidline, panose.bXHeight])
    body += struct.pack("<BBIHH", 1, os2.fsSelection & 1, os2.usWeightClass, os2.fsType, 0x504C)
    body += struct.pack("<IIIIII", os2.ulUnicodeRange1, os2.ulUnicodeRange2, os2.ulUnicodeRange3, os2.ulUnicodeRange4, os2.ulCodePageRange1, os2.ulCodePageRange2)
    body += struct.pack("<IIIII", head.checkSumAdjustment, 0, 0, 0, 0)
    body += struct.pack("<H", 0)
    for number, name_id in enumerate((1, 2, 5, 4)):
        text = utf16(name(font, name_id))
        if number:
            body += struct.pack("<H", 0)
        body += struct.pack("<H", len(text)) + text
    body += struct.pack("<H", 0)
    if version >= 0x00020001:
        body += struct.pack("<H", len(root)) + root
    if version == 0x00020002:
        body += struct.pack("<II", 0, 0)
        body += struct.pack("<H", 0) + struct.pack("<H", len(signature)) + signature
        eudc_data = eudc or b""
        body += struct.pack("<II", 0, len(eudc_data)) + eudc_data
    total = 16 + len(body) + len(data)
    return struct.pack("<IIII", total, len(data), version, flags) + body + data

def write(name, data):
    with open(f"{OUT}/{name}", "wb") as handle:
        handle.write(data)

write("latin.eot", eot(f"{OUT}/latin.ttf"))
write("latin-xor.eot", eot(f"{OUT}/latin.ttf", flags=TTEMBED_XORENCRYPTDATA))
write("latin-v1.eot", eot(f"{OUT}/latin.ttf", version=0x00010000))
write("latin-v2.eot", eot(f"{OUT}/latin.ttf", version=0x00020002, root=utf16("https://example.invalid/"), signature=b"", eudc=b"EUDC-FONT"))
write("latin-mtx.eot", eot(f"{OUT}/latin.ttf", flags=TTEMBED_TTCOMPRESSED, payload=b"\x00" * 64))
write("cjk.eot", eot(f"{OUT}/cjk.ttf"))

def collection(path, fonts):
    ttc = TTCollection()
    ttc.fonts = fonts
    ttc.save(path, shareTables=True)

collection(f"{OUT}/cjk-pair.ttc", [TTFont(f"{OUT}/cjk.ttf"), renamed(f"{OUT}/cjk.ttf", "Bold", 700)])
collection(f"{OUT}/cff-pair.otc", [TTFont(f"{OUT}/cff.otf"), renamed(f"{OUT}/cff.otf", "Bold", 700)])
collection(f"{OUT}/mixed.ttc", [TTFont(f"{OUT}/latin.ttf"), TTFont(f"{OUT}/arabic.ttf"), TTFont(f"{OUT}/cff.otf")])
print("ok")
