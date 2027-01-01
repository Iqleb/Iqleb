"""Faithful port of libFuzzer's ParseOneDictionaryEntry/ParseDictionaryFile
(FuzzerUtil.cpp) to validate core/fuzz/dict/parquet.dict locally."""
import re

def parse_one(entry):
    s = entry.strip()
    if not s:
        return False, "empty"
    L, R = 0, len(s) - 1
    while L < R and s[L].isspace():
        L += 1
    while R > L and s[R].isspace():
        R -= 1
    if R - L < 2:
        return False, "too short"
    if s[R] != '"':
        return False, "no closing quote at end"
    R -= 1
    while L < R and s[L] != '"':
        L += 1
    if L >= R:
        return False, "no opening quote"
    L += 1
    out = bytearray()
    pos = L
    while pos <= R:
        v = s[pos]
        if not (v.isprintable() or v.isspace()):
            return False, "non-printable char at %d" % pos
        if v == "\\":
            if pos + 1 <= R and s[pos + 1] in '\\"':
                out.append(ord(s[pos + 1]))
                pos += 2
                continue
            if (pos + 3 <= R and s[pos + 1] == "x"
                    and re.fullmatch(r"[0-9a-fA-F]{2}", s[pos + 2:pos + 4])):
                out.append(int(s[pos + 2:pos + 4], 16))
                pos += 4
                continue
            return False, "invalid escape at %d" % pos
        out.append(ord(v))
        pos += 1
    return True, bytes(out)

def parse_file(text):
    units = []
    for lineno, s in enumerate(text.split("\n"), 1):
        p = 0
        while p < len(s) and s[p].isspace():
            p += 1
        if p == len(s):
            continue
        if s[p] == "#":
            continue
        ok, res = parse_one(s)
        if not ok:
            return lineno, res, s
        units.append(res)
    return None, units, None

text = open("core/fuzz/dict/parquet.dict", encoding="utf-8").read()
lineno, res, line = parse_file(text)
if lineno is None:
    entries = res
    print("OK: %d entries parsed" % len(entries))
    for e in entries:
        print("   %s" % e.hex())
else:
    print("FAILED line %d: %r" % (lineno, res))
    print("  %r" % line)
