import struct
import sys
from pathlib import Path

out = Path(__file__).parent

V = [
    (0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0),
    (0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1),
]
QUADS = [
    (0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4),
    (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7),
]
TRIS = [t for q in QUADS for t in ((q[0], q[1], q[2]), (q[0], q[2], q[3]))]


def sub(a, b):
    return tuple(x - y for x, y in zip(a, b))


def cross(u, v):
    return (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0])


def normal(tri):
    c = cross(sub(V[tri[1]], V[tri[0]]), sub(V[tri[2]], V[tri[0]]))
    length = sum(x * x for x in c) ** 0.5
    return tuple(x / length for x in c)


def f32(x):
    return struct.pack("<f", x)


ascii_stl = "solid cube\n"
for t in TRIS:
    n = normal(t)
    ascii_stl += "  facet normal %e %e %e\n    outer loop\n" % n
    for i in t:
        ascii_stl += "      vertex %e %e %e\n" % V[i]
    ascii_stl += "    endloop\n  endfacet\n"
ascii_stl += "endsolid cube\n"
(out / "cube.ascii.stl").write_text(ascii_stl)

binary = bytearray(b"Iqleb test cube".ljust(80, b"\0"))
binary += struct.pack("<I", len(TRIS))
for t in TRIS:
    for x in normal(t):
        binary += f32(x)
    for i in t:
        for x in V[i]:
            binary += f32(x)
    binary += b"\0\0"
(out / "cube.binary.stl").write_bytes(bytes(binary))

NORMALS = [(0, 0, -1), (0, 0, 1), (0, -1, 0), (1, 0, 0), (0, 1, 0), (-1, 0, 0)]
UV = [(0, 0), (1, 0), (1, 1), (0, 1)]
obj = "# cube with quads, normals, texture coordinates, groups and a material library\nmtllib cube.mtl\no cube\n"
for v in V:
    obj += "v %g %g %g\n" % v
for uv in UV:
    obj += "vt %g %g\n" % uv
for n in NORMALS:
    obj += "vn %g %g %g\n" % n
for k, q in enumerate(QUADS):
    if k % 3 == 0:
        obj += "g side%d\nusemtl %s\n" % (k // 3, "red" if k == 0 else "textured")
    obj += "s 1\nf " + " ".join("%d/%d/%d" % (i + 1, j + 1, k + 1) for j, i in enumerate(q)) + "\n"
(out / "cube.obj").write_text(obj)
(out / "cube.mtl").write_text(
    "newmtl red\nKa 0 0 0\nKd 0.8 0.1 0.1\nKs 1 1 1\nNs 10\nd 1\n"
    "newmtl textured\nKd 1 1 1\nmap_Kd cube.png\nmap_Bump bump.png\n"
)
(out / "no-library.obj").write_text("mtllib missing.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl gone\nf 1 2 3\n")
(out / "plain.obj").write_text("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n")

COLORS = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0), (0, 255, 255), (255, 0, 255), (128, 128, 128), (10, 20, 30)]
ply_ascii = "ply\nformat ascii 1.0\ncomment cube from the Iqleb fixture generator\nobj_info made by generate.py\nelement vertex 8\n"
ply_ascii += "property float x\nproperty float y\nproperty float z\nproperty float nx\nproperty float ny\nproperty float nz\n"
ply_ascii += "property uchar red\nproperty uchar green\nproperty uchar blue\nproperty float quality\n"
ply_ascii += "element face 6\nproperty list uchar int vertex_indices\nproperty uchar flags\nelement edge 2\nproperty int vertex1\nproperty int vertex2\nend_header\n"
for v, c in zip(V, COLORS):
    ply_ascii += "%g %g %g 0 0 1 %d %d %d 0.5\n" % (v + c)
for q in QUADS:
    ply_ascii += "4 %d %d %d %d 7\n" % q
ply_ascii += "0 1\n1 2\n"
(out / "cube.ascii.ply").write_text(ply_ascii)


def binary_ply(endian):
    e = "<" if endian == "little" else ">"
    head = "ply\nformat binary_%s_endian 1.0\nelement vertex 8\n" % endian
    head += "property float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nproperty uchar alpha\n"
    head += "element face 12\nproperty list uchar int vertex_indices\nend_header\n"
    body = bytearray()
    for v, c in zip(V, COLORS):
        body += struct.pack(e + "fff", *v) + bytes(c) + b"\xff"
    for t in TRIS:
        body += struct.pack("B", 3) + struct.pack(e + "iii", *t)
    return head.encode() + bytes(body)


(out / "cube.le.ply").write_bytes(binary_ply("little"))
(out / "cube.be.ply").write_bytes(binary_ply("big"))


def seeds(target):
    target.mkdir(parents=True, exist_ok=True)
    table = {"stl": 0, "obj": 1, "ply": 2}

    def put(name, kind, data):
        (target / name).write_bytes(bytes([table[kind]]) + data)

    stl = (out / "cube.binary.stl").read_bytes()
    put("stl_binary_cube", "stl", stl)
    put("stl_ascii_cube", "stl", (out / "cube.ascii.stl").read_bytes())
    put("stl_binary_huge_count", "stl", stl[:80] + struct.pack("<I", 0xFFFFFFFF) + stl[84:])
    put("stl_binary_count_off_by_one", "stl", stl[:80] + struct.pack("<I", 13) + stl[84:])
    put("stl_binary_truncated", "stl", stl[: len(stl) // 2])
    put("stl_ascii_nan", "stl", b"solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex nan 1 0\nendloop\nendfacet\nendsolid\n")
    put("stl_ascii_two_solids", "stl", (out / "cube.ascii.stl").read_bytes() * 2)
    put("obj_cube", "obj", (out / "cube.obj").read_bytes())
    put("obj_plain", "obj", (out / "plain.obj").read_bytes())
    put("obj_no_library", "obj", (out / "no-library.obj").read_bytes())
    put("obj_negative_indices", "obj", b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\n")
    put("obj_face_before_vertices", "obj", b"f 1 2 3\nv 0 0 0\n")
    put("obj_hostile_polygon", "obj", b"v 0 0 0\n" + b"f " + b"1 " * 20000 + b"\n")
    put("obj_nan", "obj", b"v 0 0 0\nv 1 0 0\nv nan 1 0\nf 1 2 3\n")
    put("obj_unsafe_library", "obj", b"mtllib ../../etc/passwd\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n")
    put("ply_ascii_cube", "ply", (out / "cube.ascii.ply").read_bytes())
    put("ply_little_endian_cube", "ply", (out / "cube.le.ply").read_bytes())
    put("ply_big_endian_cube", "ply", (out / "cube.be.ply").read_bytes())
    le = (out / "cube.le.ply").read_bytes()
    put("ply_truncated", "ply", le[: len(le) // 2])
    put("ply_huge_vertex_count", "ply", le.replace(b"element vertex 8", b"element vertex 4294967295"))
    put("ply_huge_face_count", "ply", le.replace(b"element face 12", b"element face 4294967295"))
    put("ply_bad_header", "ply", b"ply\nformat binary_little_endian 1.0\nelement vertex 1\nproperty complex x\nend_header\n")
    put("ply_huge_list", "ply", le[: le.index(b"end_header\n") + 11 + 8 * 16] + b"\xff" + b"\0" * 8)


if len(sys.argv) > 2 and sys.argv[1] == "--seeds":
    seeds(Path(sys.argv[2]))
