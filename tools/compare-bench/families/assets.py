import math
import struct

from harness import Case, Plan

from .common import IMAGE_PYTHON, call, command, common_versions, filee, generate, iqleb

FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
GRID = 500


def copy_font(target):
    target.write_bytes(open(FONT, "rb").read())


def fonttools(flavor, suffix):
    code = ("import sys; from fontTools.ttLib import TTFont; f=TTFont(sys.argv[1]); "
            "f.flavor=sys.argv[3] or None; f.save(sys.argv[2])")
    return command(suffix, lambda s, o: [IMAGE_PYTHON, "-I", "-c", code, s, o, flavor])


def check_font(glyphs):
    def check(path):
        from fontTools.ttLib import TTFont

        font = TTFont(path)
        found = font["maxp"].numGlyphs
        font["glyf"].compile(font)
        if found != glyphs:
            raise ValueError(f"{found} glyphs, expected {glyphs}")
        return f"{found} glyphs"

    return check


def vertex(column, row):
    return (column, row, math.sin(column / 20) * math.cos(row / 20) * 10)


def stl(target):
    with open(target, "wb") as handle:
        handle.write(bytes(80) + struct.pack("<I", GRID * GRID * 2))
        for row in range(GRID):
            for column in range(GRID):
                corners = [vertex(column, row), vertex(column + 1, row), vertex(column + 1, row + 1), vertex(column, row + 1)]
                for triangle in ((0, 1, 2), (0, 2, 3)):
                    handle.write(struct.pack("<3f", 0, 0, 1))
                    for index in triangle:
                        handle.write(struct.pack("<3f", *corners[index]))
                    handle.write(b"\0\0")


def faces_of(path):
    if path.suffix == ".obj":
        with open(path) as handle:
            return sum(len(line.split()) - 3 for line in handle if line.startswith("f "))
    data = path.read_bytes()
    if data[:5] == b"solid":
        return data.count(b"endfacet")
    return struct.unpack("<I", data[80:84])[0]


def check_model(path):
    found = faces_of(path)
    if found != GRID * GRID * 2:
        raise ValueError(f"{found} triangles, expected {GRID * GRID * 2}")
    return f"{found} triangles"


def assimp(suffix, kind):
    return command(suffix, lambda s, o: ["/usr/bin/assimp", "export", s, o, f"-f{kind}"])


def cases(corpus, paths):
    from fontTools.ttLib import TTFont

    ttf = generate(corpus / "sample.ttf", copy_font)
    woff2 = generate(corpus / "sample.woff2", lambda t: call(IMAGE_PYTHON, "-c",
        "import sys; from fontTools.ttLib import TTFont; f=TTFont(sys.argv[1]); f.flavor='woff2'; f.save(sys.argv[2])", ttf, t))
    binary = generate(corpus / "surface.stl", stl)
    text = generate(corpus / "surface.obj", lambda t: call("/usr/bin/assimp", "export", binary, t, "-fobj"))
    glyphs = TTFont(ttf)["maxp"].numGlyphs
    triangles = f"{GRID * GRID * 2:,} triangles"

    def woff2_tool(program, produced_suffix):
        def plan(inputs, out):
            return Plan([program, inputs[0]], inputs[0].with_suffix(produced_suffix))

        return plan

    return [
        Case("ttf_to_woff2", "assets", f"TTF to WOFF2 (DejaVu Sans, {glyphs} glyphs)", [ttf], {
            "iqleb": iqleb(paths, "woff2"), "woff2_compress": woff2_tool("/usr/bin/woff2_compress", ".woff2"),
            "fonttools": fonttools("woff2", "woff2"), "filee": filee(paths, "woff2"),
        }, check_font(glyphs), "Iqleb spends less effort and writes a larger WOFF2 than the other encoders."),
        Case("woff2_to_ttf", "assets", f"WOFF2 to TTF ({glyphs} glyphs)", [woff2], {
            "iqleb": iqleb(paths, "ttf"), "woff2_decompress": woff2_tool("/usr/bin/woff2_decompress", ".ttf"),
            "fonttools": fonttools("", "ttf"), "filee": filee(paths, "ttf"),
        }, check_font(glyphs)),
        Case("ttf_to_woff", "assets", f"TTF to WOFF ({glyphs} glyphs)", [ttf], {
            "iqleb": iqleb(paths, "woff"), "fonttools": fonttools("woff", "woff"), "filee": filee(paths, "woff"),
        }, check_font(glyphs)),
        Case("stl_to_obj", "assets", f"STL to OBJ ({triangles})", [binary], {
            "iqleb": iqleb(paths, "obj"), "assimp": assimp("obj", "obj"), "filee": filee(paths, "obj"),
        }, check_model, "Iqleb writes unwelded vertices, which is less work and a larger file; assimp and Filee merge them."),
        Case("obj_to_stl", "assets", f"OBJ to STL ({triangles})", [text], {
            "iqleb": iqleb(paths, "stl"), "assimp": assimp("stl", "stlb"), "filee": filee(paths, "stl"),
        }, check_model, "Writers may differ: binary or ASCII STL. Compare output size."),
    ]


def versions(paths):
    return common_versions(paths, ["iqleb", "fonttools", "assimp", "filee"])
